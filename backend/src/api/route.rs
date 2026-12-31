//! Adds routes to the app and notes, from each handler's own types, what it needs and answers.
//! The API docs and the access test read these notes, so neither can fall behind the code.

use axum::{
    Json, Router,
    extract::{Path, RawQuery, Request, State},
    handler::Handler,
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, NoContent, Response},
    routing::{MethodFilter, on},
};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::Serialize;

use crate::{
    auth::caller::{BrowserSession, Reader, Visitor, Writer},
    extract::{Body, Form, Id, Query},
    server::AppState,
};

/// Who may call a route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    Anyone,
    Read,
    Write,
    Browser,
}

pub type SchemaOf = fn(&mut SchemaGenerator) -> Schema;

#[derive(Debug, Clone)]
pub struct Route {
    pub method: Method,
    pub path: &'static str,
    pub tag: &'static str,
    pub summary: &'static str,
    pub need: Need,
    /// The part of the path in braces is an `Id`, not just any text.
    pub id: bool,
    pub query: Option<SchemaOf>,
    pub body: Option<SchemaOf>,
    /// The body is a form, not JSON.
    pub form: bool,
    /// `None` for an answer that is put together by hand: a page, a redirect.
    pub status: Option<StatusCode>,
    pub answer: Option<SchemaOf>,
    /// What kind of file `answer` is.
    pub media: &'static str,
}

/// The routes so far.
#[derive(Debug, Default)]
pub struct Api {
    pub router: Router<AppState>,
    pub routes: Vec<Route>,
    tag: &'static str,
}

impl Api {
    /// Groups the routes that follow under one heading in the docs.
    #[must_use]
    pub fn tag(mut self, tag: &'static str) -> Self {
        self.tag = tag;
        self
    }

    #[must_use]
    pub fn get<H, T, A>(self, path: &'static str, summary: &'static str, handler: H) -> Self
    where
        H: Handler<T, AppState> + Endpoint<A>,
        T: 'static,
    {
        self.add(Method::GET, MethodFilter::GET, path, summary, handler)
    }

    #[must_use]
    pub fn post<H, T, A>(self, path: &'static str, summary: &'static str, handler: H) -> Self
    where
        H: Handler<T, AppState> + Endpoint<A>,
        T: 'static,
    {
        self.add(Method::POST, MethodFilter::POST, path, summary, handler)
    }

    #[must_use]
    pub fn patch<H, T, A>(self, path: &'static str, summary: &'static str, handler: H) -> Self
    where
        H: Handler<T, AppState> + Endpoint<A>,
        T: 'static,
    {
        self.add(Method::PATCH, MethodFilter::PATCH, path, summary, handler)
    }

    #[must_use]
    pub fn delete<H, T, A>(self, path: &'static str, summary: &'static str, handler: H) -> Self
    where
        H: Handler<T, AppState> + Endpoint<A>,
        T: 'static,
    {
        self.add(Method::DELETE, MethodFilter::DELETE, path, summary, handler)
    }

    fn add<H, T, A>(
        mut self,
        method: Method,
        filter: MethodFilter,
        path: &'static str,
        summary: &'static str,
        handler: H,
    ) -> Self
    where
        H: Handler<T, AppState> + Endpoint<A>,
        T: 'static,
    {
        let mut route = Route {
            method,
            path,
            tag: self.tag,
            summary,
            need: Need::Anyone,
            id: false,
            query: None,
            body: None,
            form: false,
            status: None,
            answer: None,
            media: "application/json",
        };
        H::describe(&mut route);
        self.routes.push(route);
        self.router = self.router.route(path, on(filter, handler));
        self
    }
}

/// A handler whose arguments and answer describe themselves.
pub trait Endpoint<Arguments> {
    fn describe(route: &mut Route);
}

macro_rules! endpoint {
    ($($part:ident)*) => {
        impl<F, Fut, R, E, $($part),*> Endpoint<($($part,)*)> for F
        where
            F: Fn($($part),*) -> Fut,
            Fut: Future<Output = Result<R, E>>,
            R: Answer,
            $($part: Part),*
        {
            fn describe(route: &mut Route) {
                $($part::describe(route);)*
                R::describe(route);
            }
        }
    };
}
endpoint!(A);
endpoint!(A B);
endpoint!(A B C);
endpoint!(A B C D);

/// One argument of a handler.
pub trait Part {
    fn describe(_: &mut Route) {}
}

impl Part for State<AppState> {}
impl Part for HeaderMap {}
impl Part for RawQuery {}
impl Part for Request {}
impl Part for Visitor {}
impl<T> Part for Path<T> {}

impl Part for Id {
    fn describe(route: &mut Route) {
        route.id = true;
    }
}

impl Part for Reader {
    fn describe(route: &mut Route) {
        route.need = Need::Read;
    }
}

impl Part for Writer {
    fn describe(route: &mut Route) {
        route.need = Need::Write;
    }
}

impl Part for BrowserSession {
    fn describe(route: &mut Route) {
        route.need = Need::Browser;
    }
}

impl<T: JsonSchema> Part for Query<T> {
    fn describe(route: &mut Route) {
        route.query = Some(SchemaGenerator::subschema_for::<T>);
    }
}

impl<T: JsonSchema> Part for Body<T> {
    fn describe(route: &mut Route) {
        route.body = Some(SchemaGenerator::subschema_for::<T>);
    }
}

impl<T: JsonSchema> Part for Form<T> {
    fn describe(route: &mut Route) {
        route.body = Some(SchemaGenerator::subschema_for::<T>);
        route.form = true;
    }
}

/// What a handler returns when it succeeds.
pub trait Answer: IntoResponse {
    fn describe(_: &mut Route) {}
}

impl Answer for Response {}

impl Answer for NoContent {
    fn describe(route: &mut Route) {
        route.status = Some(StatusCode::NO_CONTENT);
    }
}

impl<T: Serialize + JsonSchema> Answer for Json<T> {
    fn describe(route: &mut Route) {
        route.status = Some(StatusCode::OK);
        route.answer = Some(SchemaGenerator::subschema_for::<T>);
    }
}

/// A 201 with the new item.
#[derive(Debug)]
pub struct Created<T>(pub T);

impl<T: Serialize> IntoResponse for Created<T> {
    fn into_response(self) -> Response {
        (StatusCode::CREATED, Json(self.0)).into_response()
    }
}

impl<T: Serialize + JsonSchema> Answer for Created<T> {
    fn describe(route: &mut Route) {
        route.status = Some(StatusCode::CREATED);
        route.answer = Some(SchemaGenerator::subschema_for::<T>);
    }
}

/// A table to download and open in a spreadsheet.
#[derive(Debug)]
pub struct Csv {
    pub name: String,
    pub text: String,
}

impl IntoResponse for Csv {
    fn into_response(self) -> Response {
        let headers = [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_owned()),
            (header::CONTENT_DISPOSITION, format!(r#"attachment; filename="{}.csv""#, self.name)),
            // Cloudflare keeps .csv files by default, and would hand them out without asking us.
            (header::CACHE_CONTROL, "private, no-store".to_owned()),
        ];
        (headers, self.text).into_response()
    }
}

impl Answer for Csv {
    fn describe(route: &mut Route) {
        route.status = Some(StatusCode::OK);
        route.media = "text/csv";
        route.answer = Some(SchemaGenerator::subschema_for::<String>);
    }
}
