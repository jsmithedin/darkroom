//! Field types that check themselves as they are read, for REST bodies and MCP arguments alike.
//!
//! Numbers may arrive as text (`"400"`): the Python app accepted that, and AI clients send it.

use std::{borrow::Cow, fmt, marker::PhantomData, str::FromStr};

use chrono::{Datelike, NaiveDate};
use rust_decimal::{Decimal, prelude::ToPrimitive};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize, de};

/// A whole number from `MIN` to `MAX`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Int<const MIN: i32, const MAX: i32>(i32);

impl<const MIN: i32, const MAX: i32> Int<MIN, MAX> {
    /// For constants: one that is out of range does not compile.
    #[must_use]
    pub const fn fixed<const VALUE: i32>() -> Self {
        const { assert!(MIN <= VALUE && VALUE <= MAX) }
        Self(VALUE)
    }

    #[must_use]
    pub fn get(self) -> i32 {
        self.0
    }

    /// The same number below zero, in the range that mirrors this one.
    #[must_use]
    pub fn negated<const LEAST: i32, const MOST: i32>(self) -> Int<LEAST, MOST> {
        const { assert!(LEAST == -MAX && MOST == -MIN) }
        Int(-self.0)
    }
}

/// Zero, for the types whose range includes it.
impl<const MAX: i32> Default for Int<0, MAX> {
    fn default() -> Self {
        Self(0)
    }
}

impl<'de, const MIN: i32, const MAX: i32> Deserialize<'de> for Int<MIN, MAX> {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        let number = number(input, "a valid integer")?;
        if !number.is_integer() {
            return Err(de::Error::custom("Input should be a valid integer"));
        }
        if number < Decimal::from(MIN) {
            return Err(de::Error::custom(at_least(MIN)));
        }
        match number.to_i32() {
            Some(n) if n <= MAX => Ok(Self(n)),
            _ => Err(de::Error::custom(format!("Input should be less than or equal to {MAX}"))),
        }
    }
}

fn at_least(min: i32) -> String {
    if min == 1 {
        return "Input should be greater than 0".into();
    }
    format!("Input should be greater than or equal to {min}")
}

/// An exact number above zero, stored in a `numeric(DIGITS, PLACES)` column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Exact<const DIGITS: u32, const PLACES: u32>(Decimal);

impl<const DIGITS: u32, const PLACES: u32> Exact<DIGITS, PLACES> {
    #[must_use]
    pub fn get(self) -> Decimal {
        self.0
    }
}

impl<'de, const DIGITS: u32, const PLACES: u32> Deserialize<'de> for Exact<DIGITS, PLACES> {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        let number = number(input, "a valid decimal")?.normalize();
        if number <= Decimal::ZERO {
            return Err(de::Error::custom("Input should be greater than 0"));
        }
        if number.scale() > PLACES {
            return Err(de::Error::custom(format!(
                "Decimal input should have no more than {PLACES} decimal places"
            )));
        }
        let whole = DIGITS - PLACES;
        if number.trunc() >= Decimal::from(10_u64.pow(whole)) {
            return Err(de::Error::custom(format!(
                "Decimal input should have no more than {whole} digits before the decimal point"
            )));
        }
        Ok(Self(number))
    }
}

/// Read a JSON number, or the same number as text, without going through a float.
fn number<'de, D: Deserializer<'de>>(
    input: D,
    expected: &'static str,
) -> Result<Decimal, D::Error> {
    struct Number(&'static str);
    impl de::Visitor<'_> for Number {
        type Value = Decimal;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(self.0)
        }
        fn visit_i64<E: de::Error>(self, n: i64) -> Result<Decimal, E> {
            Ok(n.into())
        }
        fn visit_u64<E: de::Error>(self, n: u64) -> Result<Decimal, E> {
            Ok(n.into())
        }
        fn visit_f64<E: de::Error>(self, n: f64) -> Result<Decimal, E> {
            // The shortest text that reads back as this float is what the sender wrote.
            self.visit_str(&n.to_string())
        }
        fn visit_str<E: de::Error>(self, text: &str) -> Result<Decimal, E> {
            Decimal::from_str(text.trim())
                .map_err(|_| E::custom(format!("Input should be {}", self.0)))
        }
    }
    input.deserialize_any(Number(expected))
}

/// A day, written `YYYY-MM-DD` and no other way. `NaiveDate` reads `05-01-26` as a day in the year
/// 5, so no input uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Day(NaiveDate);

impl Day {
    #[must_use]
    pub fn get(self) -> NaiveDate {
        self.0
    }
}

impl<'de> Deserialize<'de> for Day {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        let text = String::deserialize(input)?;
        let day = NaiveDate::parse_from_str(&text, "%Y-%m-%d").ok();
        // Writing it out again shows whether it was in full. The Python app, which a rollback starts,
        // cannot read years before 1.
        day.filter(|day| day.to_string() == text && day.year() > 0)
            .map(Self)
            .ok_or_else(|| de::Error::custom("Input should be a valid date, written YYYY-MM-DD"))
    }
}

/// Yes or no, which may arrive as text or as 1 and 0, as in a query string.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Flag(pub bool);

impl Flag {
    /// For `#[serde(default = "Flag::yes")]`.
    #[must_use]
    pub fn yes() -> Self {
        Self(true)
    }
}

impl<'de> Deserialize<'de> for Flag {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        struct YesOrNo;
        impl de::Visitor<'_> for YesOrNo {
            type Value = Flag;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("true or false")
            }
            fn visit_bool<E: de::Error>(self, value: bool) -> Result<Flag, E> {
                Ok(Flag(value))
            }
            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Flag, E> {
                self.visit_str(&value.to_string())
            }
            fn visit_str<E: de::Error>(self, text: &str) -> Result<Flag, E> {
                match text.to_ascii_lowercase().as_str() {
                    "true" | "1" | "yes" | "on" | "t" | "y" => Ok(Flag(true)),
                    "false" | "0" | "no" | "off" | "f" | "n" => Ok(Flag(false)),
                    _ => Err(E::custom("Input should be true or false")),
                }
            }
        }
        input.deserialize_any(YesOrNo)
    }
}

/// Free text of at most `MAX` characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text<const MAX: usize>(String);

/// A short label: spaces around it are dropped and something must be left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name<const MAX: usize>(String);

fn text<E: de::Error>(text: String, max: usize) -> Result<String, E> {
    if text.chars().count() > max {
        return Err(E::custom(format!("String should have at most {max} characters")));
    }
    if text.contains('\0') {
        return Err(E::custom("String should not contain a null character")); // Postgres refuses it
    }
    Ok(text)
}

macro_rules! string_type {
    ($name:ident) => {
        impl<const MAX: usize> $name<MAX> {
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
            #[must_use]
            pub fn into_string(self) -> String {
                self.0
            }
        }
    };
}
string_type!(Text);
string_type!(Name);

impl<'de, const MAX: usize> Deserialize<'de> for Text<MAX> {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        text(String::deserialize(input)?, MAX).map(Self)
    }
}

impl<'de, const MAX: usize> Deserialize<'de> for Name<MAX> {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        let name = text(String::deserialize(input)?.trim().to_owned(), MAX)?;
        if name.is_empty() {
            return Err(de::Error::custom("String should have at least 1 character"));
        }
        Ok(Self(name))
    }
}

impl<const MAX: usize> TryFrom<String> for Text<MAX> {
    type Error = de::value::Error;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        text(value, MAX).map(Self)
    }
}

/// A field of a PATCH that may be cleared: left out, `null`, or a new value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Patch<T> {
    #[default]
    Missing,
    Null,
    Value(T),
}

impl<T> Patch<T> {
    #[must_use]
    pub fn is_missing(&self) -> bool {
        matches!(self, Self::Missing)
    }

    /// Changes a field that may be empty.
    pub fn apply(self, field: &mut Option<T>) {
        match self {
            Self::Missing => {}
            Self::Null => *field = None,
            Self::Value(value) => *field = Some(value),
        }
    }

    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Patch<U> {
        match self {
            Self::Missing => Patch::Missing,
            Self::Null => Patch::Null,
            Self::Value(value) => Patch::Value(f(value)),
        }
    }
}

/// Use with `#[serde(default)]`, which is what makes a field that is left out `Missing`.
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Patch<T> {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        Ok(Option::deserialize(input)?.map_or(Self::Null, Self::Value))
    }
}

/// `#[serde(default, deserialize_with = "not_null")]`: a field of a PATCH that may be left out but
/// not cleared.
pub fn not_null<'de, D, T>(input: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct NotNull<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> de::Visitor<'de> for NotNull<T> {
        type Value = Option<T>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a value")
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Err(E::custom("cannot be null"))
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            self.visit_none()
        }
        fn visit_some<D: Deserializer<'de>>(self, input: D) -> Result<Self::Value, D::Error> {
            T::deserialize(input).map(Some)
        }
    }
    input.deserialize_option(NotNull(PhantomData))
}

/// Schemas for the API docs and for the MCP tools' arguments, written in place.
macro_rules! schema {
    ([$($limits:tt)*] $name:ty, $schema:tt) => {
        impl<$($limits)*> JsonSchema for $name {
            fn inline_schema() -> bool {
                true
            }
            fn schema_name() -> Cow<'static, str> {
                stringify!($name).into()
            }
            fn json_schema(_: &mut SchemaGenerator) -> Schema {
                json_schema!($schema)
            }
        }
    };
}
schema!([] Flag, { "type": "boolean" });
schema!([] Day, { "type": "string", "format": "date" });
schema!([const MIN: i32, const MAX: i32] Int<MIN, MAX>,
    { "type": "integer", "minimum": MIN, "maximum": MAX });
schema!([const DIGITS: u32, const PLACES: u32] Exact<DIGITS, PLACES>,
    { "type": "number", "exclusiveMinimum": 0 });
schema!([const MAX: usize] Text<MAX>, { "type": "string", "maxLength": MAX });
schema!([const MAX: usize] Name<MAX>, { "type": "string", "minLength": 1, "maxLength": MAX });

impl<T: JsonSchema> JsonSchema for Patch<T> {
    fn inline_schema() -> bool {
        true
    }
    fn schema_name() -> Cow<'static, str> {
        Option::<T>::schema_name()
    }
    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        Option::<T>::json_schema(generator)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{from_str, from_value, json};

    use super::*;

    type Ei = Exact<7, 2>;

    #[test]
    fn whole_numbers_may_arrive_as_text() {
        for good in ["5", r#""5""#, r#"" 5 ""#, "5.0"] {
            assert_eq!(from_str::<Int<1, 10>>(good).unwrap().get(), 5, "{good}");
        }
        for bad in ["1.5", r#""five""#, r#""""#, "true", "null", "[5]", "99999999999"] {
            assert!(from_str::<Int<1, 10>>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn whole_numbers_stay_in_range() {
        let error = |text: &str| from_str::<Int<1, 10>>(text).unwrap_err().to_string();
        assert!(error("0").starts_with("Input should be greater than 0"));
        assert!(error("11").starts_with("Input should be less than or equal to 10"));
        let error = from_str::<Int<-10, -1>>("-11").unwrap_err().to_string();
        assert!(error.starts_with("Input should be greater than or equal to -10"));
        assert_eq!(from_str::<Int<-10, -1>>("-10").unwrap().get(), -10);
    }

    #[test]
    fn decimals_are_exact_and_may_arrive_as_text() {
        for (given, exact) in
            [("400", "400"), (r#""400""#, "400"), (r#""9.50""#, "9.5"), ("0.1", "0.1")]
        {
            assert_eq!(from_str::<Ei>(given).unwrap().get().to_string(), exact, "{given}");
        }
        for bad in ["0", "-1", "1.234", "100000", r#""4oo""#, "true", r#""NaN""#] {
            assert!(from_str::<Ei>(bad).is_err(), "{bad}");
        }
        assert_eq!(from_str::<Ei>("99999.99").unwrap().get().to_string(), "99999.99");
    }

    #[test]
    fn a_date_is_a_real_day_written_in_full() {
        let day = from_str::<Day>(r#""2028-02-29""#).unwrap().get();
        assert_eq!(day.to_string(), "2028-02-29");
        for bad in [
            "05-01-26",
            "26-12-31",
            "1-1-1",
            "2026-1-5",
            "0000-01-01",
            "-0001-01-01",
            "+2026-01-05",
            "2026-02-29",
            "2026-01-05T00:00:00",
            "2026/01/05",
            "２026-01-05",
            "",
        ] {
            let error = from_value::<Day>(json!(bad)).unwrap_err().to_string();
            assert!(error.contains("YYYY-MM-DD"), "{bad}: {error}");
        }
        assert!(from_str::<Day>("20260105").is_err());
    }

    #[test]
    fn a_flag_is_read_however_it_is_written() {
        for (text, value) in [("true", true), ("0", false), (r#""True""#, true), (r#""no""#, false)]
        {
            assert_eq!(from_str::<Flag>(text).unwrap(), Flag(value), "{text}");
        }
        for bad in ["2", r#""maybe""#, "null", "[]"] {
            assert!(from_str::<Flag>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn names_are_trimmed_and_text_is_not() {
        assert_eq!(from_value::<Name<5>>(json!("  FM2 ")).unwrap().as_str(), "FM2");
        assert_eq!(from_value::<Text<5>>(json!(" a ")).unwrap().as_str(), " a ");
        for bad in [json!("   "), json!("123456"), json!(1), json!("a\0")] {
            assert!(from_value::<Name<5>>(bad.clone()).is_err(), "{bad}");
        }
        // Characters are counted, not bytes.
        assert!(from_value::<Text<5>>(json!("ééééé")).is_ok());
        assert!(from_value::<Text<5>>(json!("éééééé")).is_err());
    }

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Change {
        #[serde(default)]
        notes: Patch<Text<10>>,
        #[serde(default, deserialize_with = "not_null")]
        ei: Option<Ei>,
    }

    #[test]
    fn a_missing_field_is_not_a_null_one() {
        let change: Change = from_str("{}").unwrap();
        assert_eq!((change.notes, change.ei), (Patch::Missing, None));
        assert_eq!(from_str::<Change>(r#"{"notes": null}"#).unwrap().notes, Patch::Null);
        let set = from_str::<Change>(r#"{"notes": "x", "ei": 400}"#).unwrap();
        assert_eq!(set.notes.map(Text::into_string), Patch::Value("x".to_owned()));
        assert!(set.ei.is_some());
        let refused = from_str::<Change>(r#"{"ei": null}"#).unwrap_err().to_string();
        assert!(refused.starts_with("cannot be null"), "{refused}");
        assert!(from_str::<Change>(r#"{"extra": 1}"#).is_err());
    }

    #[test]
    fn a_patch_keeps_clears_or_replaces() {
        for (patch, after) in
            [(Patch::Missing, Some(1)), (Patch::Null, None), (Patch::Value(2), Some(2))]
        {
            let mut field = Some(1);
            patch.apply(&mut field);
            assert_eq!(field, after);
        }
    }
}
