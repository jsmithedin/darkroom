//! The six lists everything else points at. Items are archived, never deleted. Cameras and lenses
//! are also the gear inventory, so they have a status, and gear that has gone is archived.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sqlx::{PgConnection, PgPool, error::DatabaseError};
use uuid::Uuid;

use crate::{
    auth::principal::Principal,
    domain::input::{Exact, Flag, Int, Name, Patch, Text},
    error::{AppError, Result},
    extract::Check,
};

/// The six reference tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RefKind {
    Cameras,
    Lenses,
    Developers,
    Filters,
    Films,
    Formats,
}

impl RefKind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cameras => "cameras",
            Self::Lenses => "lenses",
            Self::Developers => "developers",
            Self::Filters => "filters",
            Self::Films => "films",
            Self::Formats => "formats",
        }
    }

    #[must_use]
    pub fn singular(self) -> &'static str {
        match self {
            Self::Cameras => "camera",
            Self::Lenses => "lens",
            Self::Developers => "developer",
            Self::Filters => "filter",
            Self::Films => "film",
            Self::Formats => "format",
        }
    }
}

/// The name of an item of any kind, and when it was archived.
pub(super) async fn find(
    db: &mut PgConnection,
    kind: RefKind,
    id: Uuid,
) -> Result<Option<(String, Option<DateTime<Utc>>)>> {
    let item = sqlx::query!(
        r#"SELECT name AS "name!", archived_at FROM (
               SELECT 'cameras' AS kind, id, name, archived_at FROM cameras
               UNION ALL SELECT 'lenses', id, name, archived_at FROM lenses
               UNION ALL SELECT 'developers', id, name, archived_at FROM developers
               UNION ALL SELECT 'filters', id, name, archived_at FROM filters
               UNION ALL SELECT 'films', id, name, archived_at FROM films
               UNION ALL SELECT 'formats', id, name, archived_at FROM formats
           ) items WHERE kind = $1 AND id = $2"#,
        kind.as_str(),
        id,
    );
    Ok(item.fetch_optional(db).await?.map(|item| (item.name, item.archived_at)))
}

/// The id of an item, archived or not, by its name in any case.
pub async fn id_of(pool: &PgPool, kind: RefKind, name: &str) -> Result<Option<Uuid>> {
    let id = sqlx::query_scalar!(
        r#"SELECT id AS "id!" FROM (
               SELECT 'cameras' AS kind, id, name FROM cameras
               UNION ALL SELECT 'lenses', id, name FROM lenses
               UNION ALL SELECT 'developers', id, name FROM developers
               UNION ALL SELECT 'filters', id, name FROM filters
               UNION ALL SELECT 'films', id, name FROM films
               UNION ALL SELECT 'formats', id, name FROM formats
           ) items WHERE kind = $1 AND name = $2::citext"#,
        kind.as_str(),
        name as _,
    );
    Ok(id.fetch_optional(pool).await?)
}

/// The item must exist; it may be archived.
pub(super) async fn require(db: &mut PgConnection, kind: RefKind, id: Uuid) -> Result<()> {
    let found = find(db, kind, id).await?;
    let unknown = || AppError::Rejected(format!("Unknown {}.", kind.singular()));
    found.map(|_| ()).ok_or_else(unknown)
}

/// Whether a camera or lens is still here.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, sqlx::Type,
)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "varchar", rename_all = "snake_case")]
pub enum Status {
    #[default]
    Owned,
    Sold,
    GivenAway,
    Broken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "varchar", rename_all = "snake_case")]
pub enum FilmType {
    Bw,
    Colour,
    Slide,
}

/// A film as other things mention it.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct FilmRef {
    pub id: Uuid,
    pub name: String,
    pub r#type: FilmType,
}

/// Any other item as other things mention it.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ItemRef {
    pub id: Uuid,
    pub name: String,
}

type Label = Name<100>;
type BoxIso = Int<1, 102_400>;
type Focal = Int<1, 10_000>;
type Aperture = Exact<4, 1>;

/// One kind of item. The rules below are the same for all of them.
pub trait Item: Serialize + JsonSchema + Send + Sync + Sized + 'static {
    const KIND: RefKind;
    type New: DeserializeOwned + Check + JsonSchema + Into<Self> + Send + 'static;
    type Change: DeserializeOwned + Check + JsonSchema + Send + 'static;

    fn change(&mut self, change: Self::Change);
    fn name(&self) -> &str;
    fn archived_at(&mut self) -> &mut Option<DateTime<Utc>>;
    fn status(&self) -> Status {
        Status::Owned
    }
    /// Whether the fields agree with each other.
    fn check(&self) -> Result<()> {
        Ok(())
    }

    fn list(
        pool: &PgPool,
        include_archived: bool,
    ) -> impl Future<Output = sqlx::Result<Vec<Self>>> + Send;
    /// The item, locked until the transaction ends.
    fn load(
        db: &mut PgConnection,
        id: Uuid,
    ) -> impl Future<Output = sqlx::Result<Option<Self>>> + Send;
    /// Whether another item has this one's name and, if so, whether that one is archived.
    fn same_name(
        &self,
        db: &mut PgConnection,
    ) -> impl Future<Output = sqlx::Result<Option<bool>>> + Send;
    /// Adds or replaces the item.
    fn store(
        &self,
        db: &mut PgConnection,
        by: Uuid,
    ) -> impl Future<Output = sqlx::Result<Self>> + Send;
}

pub async fn create<T: Item>(pool: &PgPool, who: &Principal, new: T::New) -> Result<T> {
    let mut item: T = new.into();
    if item.status() != Status::Owned {
        *item.archived_at() = Some(Utc::now());
    }
    save(&mut *pool.acquire().await?, who, &item).await
}

pub async fn update<T: Item>(
    pool: &PgPool,
    who: &Principal,
    id: Uuid,
    change: T::Change,
) -> Result<T> {
    let mut tx = pool.begin().await?;
    let mut item: T = load(&mut tx, id).await?;
    let was = item.status();
    item.change(change);
    if item.status() != Status::Owned {
        item.archived_at().get_or_insert_with(Utc::now);
    } else if was != Status::Owned {
        *item.archived_at() = None;
    }
    let item = save(&mut tx, who, &item).await?;
    tx.commit().await?;
    Ok(item)
}

pub async fn set_archived<T: Item>(
    pool: &PgPool,
    who: &Principal,
    id: Uuid,
    archived: bool,
) -> Result<T> {
    let mut tx = pool.begin().await?;
    let mut item: T = load(&mut tx, id).await?;
    let gone = match item.status() {
        Status::Owned => None,
        Status::Sold => Some("sold"),
        Status::GivenAway => Some("given away"),
        Status::Broken => Some("broken"),
    };
    if let (Some(gone), false) = (gone, archived) {
        let message = format!("'{}' is marked {gone}; mark it owned first.", item.name());
        return Err(AppError::Conflict(message));
    }
    if item.archived_at().is_some() != archived {
        *item.archived_at() = archived.then(Utc::now);
        item = item.store(&mut tx, who.user_id).await?;
        tx.commit().await?;
    }
    Ok(item)
}

async fn load<T: Item>(db: &mut PgConnection, id: Uuid) -> Result<T> {
    let missing = || AppError::NotFound(format!("No such {}.", T::KIND.singular()));
    T::load(db, id).await?.ok_or_else(missing)
}

async fn save<T: Item>(db: &mut PgConnection, who: &Principal, item: &T) -> Result<T> {
    let duplicate = |note: &str| {
        let (kind, name) = (T::KIND.singular(), item.name());
        AppError::Conflict(format!("A {kind} named '{name}' already exists.{note}"))
    };
    match item.same_name(db).await? {
        Some(true) => return Err(duplicate(" It is archived; unarchive it instead.")),
        Some(false) => return Err(duplicate("")),
        None => item.check()?,
    }
    item.store(db, who.user_id).await.map_err(|error| {
        // Someone else took the name since we looked.
        let taken = error.as_database_error().is_some_and(DatabaseError::is_unique_violation);
        if taken { duplicate("") } else { error.into() }
    })
}

/// The queries that are the same for every table but for its name and columns.
macro_rules! table {
    ($table:literal, $columns:literal) => {
        fn name(&self) -> &str {
            &self.name
        }

        fn archived_at(&mut self) -> &mut Option<DateTime<Utc>> {
            &mut self.archived_at
        }

        async fn list(pool: &PgPool, include_archived: bool) -> sqlx::Result<Vec<Self>> {
            sqlx::query_as!(
                Self,
                "SELECT id, name, archived_at, created_at, updated_at"
                    + $columns
                    + " FROM "
                    + $table
                    + " WHERE $1 OR archived_at IS NULL ORDER BY name",
                include_archived,
            )
            .fetch_all(pool)
            .await
        }

        async fn load(db: &mut PgConnection, id: Uuid) -> sqlx::Result<Option<Self>> {
            sqlx::query_as!(
                Self,
                "SELECT id, name, archived_at, created_at, updated_at"
                    + $columns
                    + " FROM "
                    + $table
                    + " WHERE id = $1 FOR UPDATE",
                id,
            )
            .fetch_optional(db)
            .await
        }

        async fn same_name(&self, db: &mut PgConnection) -> sqlx::Result<Option<bool>> {
            sqlx::query_scalar!(
                "SELECT archived_at IS NOT NULL AS \"archived!\" FROM "
                    + $table
                    + " WHERE name = $1::citext AND id <> $2", // without the cast, case matters
                self.name as _,
                self.id,
            )
            .fetch_optional(db)
            .await
        }
    };
}

// Developers, filters and formats have a name and nothing else.

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewNamed {
    pub name: Label,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NamedChange {
    #[serde(default)]
    name: Option<Label>,
}

impl Check for NewNamed {}
impl Check for NamedChange {}

macro_rules! named {
    ($item:ident, $kind:ident, $table:literal) => {
        #[derive(Debug, Serialize, JsonSchema)]
        pub struct $item {
            pub id: Uuid,
            pub name: String,
            pub archived_at: Option<DateTime<Utc>>,
            pub created_at: DateTime<Utc>,
            pub updated_at: DateTime<Utc>,
        }

        impl From<NewNamed> for $item {
            fn from(new: NewNamed) -> Self {
                Self {
                    id: Uuid::new_v4(),
                    name: new.name.into_string(),
                    archived_at: None,
                    created_at: Utc::now(),
                    updated_at: Utc::now(),
                }
            }
        }

        impl Item for $item {
            const KIND: RefKind = RefKind::$kind;
            type New = NewNamed;
            type Change = NamedChange;

            fn change(&mut self, change: NamedChange) {
                set(&mut self.name, change.name.map(Name::into_string));
            }

            table!($table, "");

            async fn store(&self, db: &mut PgConnection, by: Uuid) -> sqlx::Result<Self> {
                sqlx::query_as!(
                    Self,
                    "INSERT INTO "
                        + $table
                        + " (id, name, archived_at, created_by, updated_by)
                         VALUES ($1, $2, $3, $4, $4)
                         ON CONFLICT (id) DO UPDATE SET
                             name = excluded.name, archived_at = excluded.archived_at,
                             updated_by = excluded.updated_by, updated_at = now()
                         RETURNING id, name, archived_at, created_at, updated_at",
                    self.id,
                    self.name,
                    self.archived_at,
                    by,
                )
                .fetch_one(db)
                .await
            }
        }
    };
}
named!(Developer, Developers, "developers");
named!(Filter, Filters, "filters");
named!(Format, Formats, "formats");

/// A `null` for something that cannot be empty means the same as leaving it out.
fn set<T>(field: &mut T, new: Option<T>) {
    if let Some(new) = new {
        *field = new;
    }
}

// Films.

#[derive(Debug, Serialize, JsonSchema)]
pub struct Film {
    pub id: Uuid,
    pub name: String,
    pub archived_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub r#type: FilmType,
    pub box_iso: i32,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewFilm {
    pub name: Label,
    pub r#type: FilmType,
    pub box_iso: BoxIso,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilmChange {
    #[serde(default)]
    name: Option<Label>,
    #[serde(default)]
    r#type: Option<FilmType>,
    #[serde(default)]
    box_iso: Option<BoxIso>,
}

impl Check for NewFilm {}
impl Check for FilmChange {}

impl From<NewFilm> for Film {
    fn from(new: NewFilm) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: new.name.into_string(),
            archived_at: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            r#type: new.r#type,
            box_iso: new.box_iso.get(),
        }
    }
}

impl Item for Film {
    const KIND: RefKind = RefKind::Films;
    type New = NewFilm;
    type Change = FilmChange;

    fn change(&mut self, change: FilmChange) {
        set(&mut self.name, change.name.map(Name::into_string));
        set(&mut self.r#type, change.r#type);
        set(&mut self.box_iso, change.box_iso.map(Int::get));
    }

    table!("films", r#", type AS "type: _", box_iso"#);

    async fn store(&self, db: &mut PgConnection, by: Uuid) -> sqlx::Result<Self> {
        sqlx::query_as!(
            Self,
            r#"INSERT INTO films (id, name, archived_at, type, box_iso, created_by, updated_by)
               VALUES ($1, $2, $3, $4, $5, $6, $6)
               ON CONFLICT (id) DO UPDATE SET
                   name = excluded.name, archived_at = excluded.archived_at,
                   type = excluded.type, box_iso = excluded.box_iso,
                   updated_by = excluded.updated_by, updated_at = now()
               RETURNING id, name, archived_at, created_at, updated_at,
                         type AS "type: _", box_iso"#,
            self.id,
            self.name,
            self.archived_at,
            self.r#type as FilmType,
            self.box_iso,
            by,
        )
        .fetch_one(db)
        .await
    }
}

// Cameras.

#[derive(Debug, Serialize, JsonSchema)]
pub struct Camera {
    pub id: Uuid,
    pub name: String,
    pub archived_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub status: Status,
    pub mount: Option<String>,
    pub notes: Option<String>,
    pub fixed_lens: bool,
}

/// A status other than owned archives the camera.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewCamera {
    pub name: Label,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub mount: Option<Label>,
    #[serde(default)]
    pub notes: Option<Text<2000>>,
    #[serde(default)]
    pub fixed_lens: Flag,
}

#[derive(Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CameraChange {
    #[serde(default)]
    pub name: Option<Label>,
    #[serde(default)]
    pub status: Option<Status>,
    #[serde(default)]
    pub mount: Patch<Label>,
    #[serde(default)]
    pub notes: Patch<Text<2000>>,
    #[serde(default)]
    pub fixed_lens: Option<Flag>,
}

impl Check for NewCamera {}
impl Check for CameraChange {}

impl From<NewCamera> for Camera {
    fn from(new: NewCamera) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: new.name.into_string(),
            archived_at: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            status: new.status,
            mount: new.mount.map(Name::into_string),
            notes: new.notes.map(Text::into_string),
            fixed_lens: new.fixed_lens.0,
        }
    }
}

impl Item for Camera {
    const KIND: RefKind = RefKind::Cameras;
    type New = NewCamera;
    type Change = CameraChange;

    fn change(&mut self, change: CameraChange) {
        set(&mut self.name, change.name.map(Name::into_string));
        set(&mut self.status, change.status);
        change.mount.map(Name::into_string).apply(&mut self.mount);
        change.notes.map(Text::into_string).apply(&mut self.notes);
        set(&mut self.fixed_lens, change.fixed_lens.map(|flag| flag.0));
    }

    fn status(&self) -> Status {
        self.status
    }

    table!("cameras", r#", status AS "status: _", mount, notes, fixed_lens"#);

    async fn store(&self, db: &mut PgConnection, by: Uuid) -> sqlx::Result<Self> {
        sqlx::query_as!(
            Self,
            r#"INSERT INTO cameras (id, name, archived_at, status, mount, notes, fixed_lens,
                                    created_by, updated_by)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8)
               ON CONFLICT (id) DO UPDATE SET
                   name = excluded.name, archived_at = excluded.archived_at,
                   status = excluded.status, mount = excluded.mount, notes = excluded.notes,
                   fixed_lens = excluded.fixed_lens,
                   updated_by = excluded.updated_by, updated_at = now()
               RETURNING id, name, archived_at, created_at, updated_at,
                         status AS "status: _", mount, notes, fixed_lens"#,
            self.id,
            self.name,
            self.archived_at,
            self.status as Status,
            self.mount,
            self.notes,
            self.fixed_lens,
            by,
        )
        .fetch_one(db)
        .await
    }
}

// Lenses.

#[derive(Debug, Serialize, JsonSchema)]
pub struct Lens {
    pub id: Uuid,
    pub name: String,
    pub archived_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub status: Status,
    pub mount: Option<String>,
    pub notes: Option<String>,
    pub focal_min_mm: Option<i32>,
    pub focal_max_mm: Option<i32>,
    #[schemars(with = "Option<f64>")]
    pub max_aperture: Option<Decimal>,
}

/// `focal_max_mm` is left out for a prime. A status other than owned archives the lens.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewLens {
    pub name: Label,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub mount: Option<Label>,
    #[serde(default)]
    pub notes: Option<Text<2000>>,
    #[serde(default)]
    pub focal_min_mm: Option<Focal>,
    #[serde(default)]
    pub focal_max_mm: Option<Focal>,
    #[serde(default)]
    pub max_aperture: Option<Aperture>,
}

#[derive(Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LensChange {
    #[serde(default)]
    pub name: Option<Label>,
    #[serde(default)]
    pub status: Option<Status>,
    #[serde(default)]
    pub mount: Patch<Label>,
    #[serde(default)]
    pub notes: Patch<Text<2000>>,
    #[serde(default)]
    pub focal_min_mm: Patch<Focal>,
    #[serde(default)]
    pub focal_max_mm: Patch<Focal>,
    #[serde(default)]
    pub max_aperture: Patch<Aperture>,
}

impl Check for NewLens {}
impl Check for LensChange {}

impl From<NewLens> for Lens {
    fn from(new: NewLens) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: new.name.into_string(),
            archived_at: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            status: new.status,
            mount: new.mount.map(Name::into_string),
            notes: new.notes.map(Text::into_string),
            focal_min_mm: new.focal_min_mm.map(Int::get),
            focal_max_mm: new.focal_max_mm.map(Int::get),
            max_aperture: new.max_aperture.map(Exact::get),
        }
    }
}

impl Item for Lens {
    const KIND: RefKind = RefKind::Lenses;
    type New = NewLens;
    type Change = LensChange;

    fn change(&mut self, change: LensChange) {
        set(&mut self.name, change.name.map(Name::into_string));
        set(&mut self.status, change.status);
        change.mount.map(Name::into_string).apply(&mut self.mount);
        change.notes.map(Text::into_string).apply(&mut self.notes);
        change.focal_min_mm.map(Int::get).apply(&mut self.focal_min_mm);
        change.focal_max_mm.map(Int::get).apply(&mut self.focal_max_mm);
        change.max_aperture.map(Exact::get).apply(&mut self.max_aperture);
    }

    fn status(&self) -> Status {
        self.status
    }

    fn check(&self) -> Result<()> {
        match (self.focal_min_mm, self.focal_max_mm) {
            (None, Some(_)) => Err(AppError::Rejected(
                "A lens with a maximum focal length needs a minimum one too.".into(),
            )),
            (Some(min), Some(max)) if max < min => Err(AppError::Rejected(format!(
                "The maximum focal length ({max} mm) is shorter than the minimum ({min} mm)."
            ))),
            _ => Ok(()),
        }
    }

    table!(
        "lenses",
        r#", status AS "status: _", mount, notes, focal_min_mm, focal_max_mm, max_aperture"#
    );

    async fn store(&self, db: &mut PgConnection, by: Uuid) -> sqlx::Result<Self> {
        sqlx::query_as!(
            Self,
            r#"INSERT INTO lenses (id, name, archived_at, status, mount, notes, focal_min_mm,
                                   focal_max_mm, max_aperture, created_by, updated_by)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $10)
               ON CONFLICT (id) DO UPDATE SET
                   name = excluded.name, archived_at = excluded.archived_at,
                   status = excluded.status, mount = excluded.mount, notes = excluded.notes,
                   focal_min_mm = excluded.focal_min_mm, focal_max_mm = excluded.focal_max_mm,
                   max_aperture = excluded.max_aperture,
                   updated_by = excluded.updated_by, updated_at = now()
               RETURNING id, name, archived_at, created_at, updated_at, status AS "status: _",
                         mount, notes, focal_min_mm, focal_max_mm, max_aperture"#,
            self.id,
            self.name,
            self.archived_at,
            self.status as Status,
            self.mount,
            self.notes,
            self.focal_min_mm,
            self.focal_max_mm,
            self.max_aperture,
            by,
        )
        .fetch_one(db)
        .await
    }
}

// The inventory.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InventoryStatus {
    #[default]
    Owned,
    Sold,
    GivenAway,
    Broken,
    All,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Inventory {
    pub cameras: Vec<Camera>,
    pub lenses: Vec<Lens>,
}

/// Cameras and lenses with one status, archived or not, by mount and then name.
pub async fn inventory(pool: &PgPool, status: InventoryStatus) -> Result<Inventory> {
    let status = match status {
        InventoryStatus::Owned => Some(Status::Owned),
        InventoryStatus::Sold => Some(Status::Sold),
        InventoryStatus::GivenAway => Some(Status::GivenAway),
        InventoryStatus::Broken => Some(Status::Broken),
        InventoryStatus::All => None,
    };
    let cameras = sqlx::query_as!(
        Camera,
        r#"SELECT id, name, archived_at, created_at, updated_at, status AS "status: _", mount,
                  notes, fixed_lens
           FROM cameras WHERE $1::varchar IS NULL OR status = $1
           ORDER BY mount NULLS LAST, name"#,
        status as Option<Status>,
    )
    .fetch_all(pool)
    .await?;
    let lenses = sqlx::query_as!(
        Lens,
        r#"SELECT id, name, archived_at, created_at, updated_at, status AS "status: _", mount,
                  notes, focal_min_mm, focal_max_mm, max_aperture
           FROM lenses WHERE $1::varchar IS NULL OR status = $1
           ORDER BY mount NULLS LAST, name"#,
        status as Option<Status>,
    )
    .fetch_all(pool)
    .await?;
    Ok(Inventory { cameras, lenses })
}
