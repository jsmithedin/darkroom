//! The list of tools, and what is the same for all of them: reading the arguments, checking the
//! scope, wording the answer or the refusal, and noting writes in Activity.

use std::{fmt, pin::Pin, sync::LazyLock};

use rmcp::model::{CallToolResult, ContentBlock, JsonObject, Tool};
use schemars::{JsonSchema, SchemaGenerator, generate::SchemaSettings};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sqlx::PgPool;

use super::{read, write};
use crate::{
    auth::principal::{Principal, Scope},
    error::{AppError, Result},
    extract,
    services::audit,
};

pub(super) static TOOLS: LazyLock<Tools> =
    LazyLock::new(|| write::add(read::add(Tools::default())));

/// Who is asking, and the database to answer from.
#[derive(Debug, Clone)]
pub(super) struct Call {
    pub(super) pool: PgPool,
    pub(super) who: Principal,
}

/// What a tool wrote: the kind of thing, as listed in Activity, and the thing itself.
pub(super) struct Wrote<T>(pub(super) &'static str, pub(super) T);

type Answer = Pin<Box<dyn Future<Output = Result<Value>> + Send>>;

struct Entry {
    tool: Tool,
    needs: Scope,
    run: Box<dyn Fn(Call, JsonObject) -> Answer + Send + Sync>,
}

#[derive(Default)]
pub(super) struct Tools(Vec<Entry>);

impl fmt::Debug for Tools {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.names()).finish()
    }
}

impl Tools {
    /// Adds a tool that changes nothing. Its description is the doc comment of `A`.
    #[must_use]
    pub(super) fn read<A, T, F, Fut>(self, name: &'static str, run: F) -> Self
    where
        A: DeserializeOwned + JsonSchema + Send,
        T: Serialize + JsonSchema,
        F: Fn(Call, A) -> Fut + Copy + Send + Sync + 'static,
        Fut: Future<Output = Result<T>> + Send + 'static,
    {
        self.add::<A, T>(name, Scope::Read, move |call, sent| {
            Box::pin(async move { to_value(&run(call, extract::arguments(sent)?).await?) })
        })
    }

    /// Adds a tool that changes something, and lists each change in Activity.
    #[must_use]
    pub(super) fn write<A, T, F, Fut>(self, name: &'static str, run: F) -> Self
    where
        A: DeserializeOwned + JsonSchema + Send,
        T: Serialize + JsonSchema + Send,
        F: Fn(Call, A) -> Fut + Copy + Send + Sync + 'static,
        Fut: Future<Output = Result<Wrote<T>>> + Send + 'static,
    {
        self.add::<A, T>(name, Scope::Write, move |call, sent| {
            Box::pin(async move {
                let Wrote(kind, item) = run(call.clone(), extract::arguments(sent)?).await?;
                let item = to_value(&item)?;
                audit::record(&call.pool, &call.who, name, kind, &item).await?;
                Ok(item)
            })
        })
    }

    fn add<A: JsonSchema, T: JsonSchema>(
        mut self,
        name: &'static str,
        needs: Scope,
        run: impl Fn(Call, JsonObject) -> Answer + Send + Sync + 'static,
    ) -> Self {
        let settings = SchemaSettings::draft2020_12().with(|s| s.meta_schema = None);
        let inline = settings.clone().with(|s| s.inline_subschemas = true);
        let mut arguments = object::<A>(inline.into_generator());
        arguments.remove("title");
        arguments.entry("properties").or_insert_with(|| json!({})); // some clients need it
        let description = match arguments.remove("description") {
            Some(Value::String(text)) => text,
            _ => String::new(),
        };
        let answer = answer::<T>(settings.for_serialize().into_generator());
        let tool = Tool::new(name, description, arguments).with_raw_output_schema(answer.into());
        self.0.push(Entry { tool, needs, run: Box::new(run) });
        self
    }

    pub(super) fn names(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|entry| entry.tool.name.as_ref())
    }

    pub(super) fn list(&self) -> Vec<Tool> {
        self.0.iter().map(|entry| entry.tool.clone()).collect()
    }

    pub(super) fn get(&self, name: &str) -> Option<&Tool> {
        self.0.iter().map(|entry| &entry.tool).find(|tool| tool.name == name)
    }

    /// `None` if there is no such tool. A refusal is an answer too: Claude reads it and may put
    /// things right.
    pub(super) async fn call(
        &self,
        name: &str,
        call: Call,
        sent: JsonObject,
    ) -> Option<CallToolResult> {
        let entry = self.0.iter().find(|entry| entry.tool.name == name)?;
        let answer = if call.who.has(entry.needs) {
            (entry.run)(call, sent).await
        } else {
            let lacks = format!("This token lacks the {} scope.", entry.needs);
            Err(AppError::Forbidden(lacks))
        };
        Some(match answer {
            Ok(value) => success(value),
            Err(error) => {
                if let AppError::Internal(cause) = &error {
                    tracing::error!(error = ?cause, tool = name, "tool failed");
                }
                let text = format!("Error executing tool {name}: {error}");
                CallToolResult::error(vec![ContentBlock::text(text)])
            }
        })
    }
}

fn to_value(answer: &impl Serialize) -> Result<Value> {
    serde_json::to_value(answer).map_err(AppError::internal)
}

/// The answer as data and, for clients that show only that, as text. The data must be an object, so
/// anything else goes in one as `result`; a list becomes a block of text for each item.
fn success(value: Value) -> CallToolResult {
    let text = |value: &Value| {
        ContentBlock::text(match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        })
    };
    let content = match &value {
        Value::Array(items) if !items.is_empty() => items.iter().map(text).collect(),
        one => vec![text(one)],
    };
    let mut result = CallToolResult::success(content);
    let data = if value.is_object() { value } else { json!({ "result": value }) };
    result.structured_content = Some(data);
    result
}

fn object<T: JsonSchema>(generator: SchemaGenerator) -> JsonObject {
    match generator.into_root_schema_for::<T>().to_value() {
        Value::Object(schema) => schema,
        _ => JsonObject::new(),
    }
}

/// The schema of `T`, put in an object as `success` does.
fn answer<T: JsonSchema>(generator: SchemaGenerator) -> JsonObject {
    let mut schema = object::<T>(generator);
    if schema.get("type").is_some_and(|kind| kind == "object") {
        return schema;
    }
    let definitions = schema.remove("$defs");
    let mut wrapped = JsonObject::new();
    wrapped.insert("type".into(), json!("object"));
    wrapped.insert("properties".into(), json!({ "result": schema }));
    wrapped.insert("required".into(), json!(["result"]));
    wrapped.extend(definitions.map(|definitions| ("$defs".into(), definitions)));
    wrapped
}
