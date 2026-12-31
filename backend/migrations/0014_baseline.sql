-- The schema as the Python app's Alembic migrations left it at revision 0014, which is where every
-- existing database is. `darkroom migrate` records this file as applied on such a database without
-- running it; only a new, empty database runs it. It has no downgrade: undoing it would drop everything.

CREATE EXTENSION IF NOT EXISTS citext WITH SCHEMA public;

COMMENT ON EXTENSION citext IS 'data type for case-insensitive character strings';

CREATE TABLE public.audit_events (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    occurred_at timestamp with time zone DEFAULT now() NOT NULL,
    user_id uuid NOT NULL,
    via character varying NOT NULL,
    token_id uuid,
    client_id character varying,
    tool character varying NOT NULL,
    entity_type character varying NOT NULL,
    entity_id uuid,
    summary jsonb NOT NULL
);

CREATE TABLE public.bulk_rolls (
    label public.citext NOT NULL,
    film_id uuid NOT NULL,
    length_mm integer NOT NULL,
    cost_pence integer,
    supplier text,
    bought_on date,
    used_before_mm integer DEFAULT 0 NOT NULL,
    finished boolean DEFAULT false NOT NULL,
    notes text,
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    CONSTRAINT ck_bulk_rolls_cost_non_negative CHECK (((cost_pence IS NULL) OR (cost_pence >= 0))),
    CONSTRAINT ck_bulk_rolls_length_positive CHECK ((length_mm > 0)),
    CONSTRAINT ck_bulk_rolls_used_before_non_negative CHECK ((used_before_mm >= 0))
);

CREATE TABLE public.cameras (
    fixed_lens boolean DEFAULT false NOT NULL,
    notes text,
    name public.citext NOT NULL,
    archived_at timestamp with time zone,
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    status character varying DEFAULT 'owned'::character varying NOT NULL,
    mount character varying,
    CONSTRAINT ck_cameras_gone_is_archived CHECK ((((status)::text = 'owned'::text) OR (archived_at IS NOT NULL))),
    CONSTRAINT ck_cameras_status CHECK (status IN ('owned', 'sold', 'given_away', 'broken'))
);

CREATE TABLE public.dev_time_refs (
    film_id uuid NOT NULL,
    ei numeric(7,2) NOT NULL,
    developer_id uuid NOT NULL,
    minutes numeric(5,2) NOT NULL,
    notes text,
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    CONSTRAINT ck_dev_time_refs_ei_positive CHECK ((ei > (0)::numeric)),
    CONSTRAINT ck_dev_time_refs_minutes_positive CHECK ((minutes > (0)::numeric))
);

CREATE TABLE public.developers (
    name public.citext NOT NULL,
    archived_at timestamp with time zone,
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid
);

CREATE TABLE public.films (
    type character varying NOT NULL,
    box_iso integer NOT NULL,
    name public.citext NOT NULL,
    archived_at timestamp with time zone,
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    CONSTRAINT ck_films_box_iso_positive CHECK ((box_iso > 0)),
    CONSTRAINT ck_films_type CHECK (type IN ('bw', 'colour', 'slide'))
);

CREATE TABLE public.filters (
    name public.citext NOT NULL,
    archived_at timestamp with time zone,
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid
);

CREATE TABLE public.formats (
    name public.citext NOT NULL,
    archived_at timestamp with time zone,
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid
);

CREATE TABLE public.import_ledger (
    tab character varying NOT NULL,
    fingerprint character varying NOT NULL,
    occurrence integer NOT NULL,
    record_id uuid,
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid
);

CREATE TABLE public.lenses (
    name public.citext NOT NULL,
    archived_at timestamp with time zone,
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    status character varying DEFAULT 'owned'::character varying NOT NULL,
    mount character varying,
    notes text,
    focal_min_mm integer,
    focal_max_mm integer,
    max_aperture numeric(4,1),
    CONSTRAINT ck_lenses_focal_min_positive CHECK ((focal_min_mm > 0)),
    CONSTRAINT ck_lenses_focal_range CHECK (((focal_max_mm IS NULL) OR ((focal_min_mm IS NOT NULL) AND (focal_max_mm >= focal_min_mm)))),
    CONSTRAINT ck_lenses_gone_is_archived CHECK ((((status)::text = 'owned'::text) OR (archived_at IS NOT NULL))),
    CONSTRAINT ck_lenses_max_aperture_positive CHECK ((max_aperture > (0)::numeric)),
    CONSTRAINT ck_lenses_status CHECK (status IN ('owned', 'sold', 'given_away', 'broken'))
);

CREATE TABLE public.loaded_rolls (
    camera_id uuid NOT NULL,
    film_id uuid NOT NULL,
    format_id uuid NOT NULL,
    ei numeric(7,2) NOT NULL,
    loaded_on date NOT NULL,
    finished_on date,
    source character varying DEFAULT 'factory'::character varying NOT NULL,
    counts_against_stock boolean DEFAULT true NOT NULL,
    notes text,
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    CONSTRAINT ck_loaded_rolls_ei_positive CHECK ((ei > (0)::numeric)),
    CONSTRAINT ck_loaded_rolls_finished_after_loaded CHECK (((finished_on IS NULL) OR (finished_on >= loaded_on))),
    CONSTRAINT ck_loaded_rolls_source CHECK (source IN ('factory', 'bulk'))
);

CREATE TABLE public.oauth_clients (
    id character varying NOT NULL,
    name character varying NOT NULL,
    redirect_uris character varying[] NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL
);

CREATE TABLE public.oauth_codes (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    client_id character varying NOT NULL,
    user_id uuid NOT NULL,
    code_hash character varying NOT NULL,
    code_challenge character varying NOT NULL,
    redirect_uri character varying NOT NULL,
    resource character varying NOT NULL,
    scopes character varying[] NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    expires_at timestamp with time zone NOT NULL,
    consumed_at timestamp with time zone
);

CREATE TABLE public.oauth_tokens (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    client_id character varying NOT NULL,
    user_id uuid NOT NULL,
    family_id uuid NOT NULL,
    access_token_hash character varying NOT NULL,
    refresh_token_hash character varying NOT NULL,
    resource character varying NOT NULL,
    scopes character varying[] NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    access_expires_at timestamp with time zone NOT NULL,
    refresh_expires_at timestamp with time zone NOT NULL,
    rotated_at timestamp with time zone,
    revoked_at timestamp with time zone
);

CREATE TABLE public.personal_access_tokens (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    user_id uuid NOT NULL,
    name character varying NOT NULL,
    prefix character varying(8) NOT NULL,
    token_hash character varying NOT NULL,
    scopes character varying[] NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    expires_at timestamp with time zone,
    last_used_at timestamp with time zone,
    revoked_at timestamp with time zone
);

CREATE TABLE public.roll_lenses (
    roll_id uuid NOT NULL,
    lens_id uuid NOT NULL,
    "position" integer NOT NULL,
    CONSTRAINT ck_roll_lenses_position_non_negative CHECK (("position" >= 0))
);

CREATE TABLE public.rolls (
    dev_date date NOT NULL,
    camera_id uuid NOT NULL,
    format_id uuid NOT NULL,
    film_id uuid NOT NULL,
    ei numeric(7,2) NOT NULL,
    developer_id uuid NOT NULL,
    dev_time_min numeric(5,2),
    filter_id uuid,
    subject text,
    notes text,
    source character varying DEFAULT 'factory'::character varying NOT NULL,
    counts_against_stock boolean DEFAULT true NOT NULL,
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    loaded_on date,
    CONSTRAINT ck_rolls_dev_time_positive CHECK (((dev_time_min IS NULL) OR (dev_time_min > (0)::numeric))),
    CONSTRAINT ck_rolls_ei_positive CHECK ((ei > (0)::numeric)),
    CONSTRAINT ck_rolls_source CHECK (source IN ('factory', 'bulk'))
);

CREATE TABLE public.sessions (
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    user_id uuid NOT NULL,
    token_hash character varying NOT NULL,
    csrf_token character varying NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    last_seen_at timestamp with time zone DEFAULT now() NOT NULL,
    expires_at timestamp with time zone NOT NULL
);

CREATE TABLE public.settings (
    singleton boolean DEFAULT true NOT NULL,
    leader_mm integer DEFAULT 250 NOT NULL,
    frame_pitch_mm integer DEFAULT 38 NOT NULL,
    timezone character varying DEFAULT 'Europe/London'::character varying NOT NULL,
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    CONSTRAINT ck_settings_frame_pitch_mm_positive CHECK ((frame_pitch_mm > 0)),
    CONSTRAINT ck_settings_leader_mm_positive CHECK ((leader_mm > 0)),
    CONSTRAINT ck_settings_singleton CHECK (singleton)
);

CREATE TABLE public.stock_movements (
    film_id uuid NOT NULL,
    format_id uuid NOT NULL,
    kind character varying NOT NULL,
    occurred_on date NOT NULL,
    rolls integer NOT NULL,
    notes text,
    cost_pence integer,
    supplier text,
    bulk_roll_id uuid,
    exposures_per_cassette integer,
    metres_mm integer,
    counted_to integer,
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid,
    count_batch_id uuid,
    CONSTRAINT ck_stock_movements_adjustment_shape CHECK ((((kind)::text <> 'adjustment'::text) OR ((counted_to IS NOT NULL) AND (counted_to >= 0) AND (cost_pence IS NULL) AND (supplier IS NULL) AND (bulk_roll_id IS NULL) AND (exposures_per_cassette IS NULL) AND (metres_mm IS NULL)))),
    CONSTRAINT ck_stock_movements_bulk_load_shape CHECK ((((kind)::text <> 'bulk_load'::text) OR ((rolls > 0) AND (bulk_roll_id IS NOT NULL) AND (exposures_per_cassette IS NOT NULL) AND (exposures_per_cassette > 0) AND (metres_mm IS NOT NULL) AND (metres_mm > 0) AND (cost_pence IS NULL) AND (supplier IS NULL) AND (counted_to IS NULL)))),
    CONSTRAINT ck_stock_movements_given_away_shape CHECK ((((kind)::text <> 'given_away'::text) OR ((rolls < 0) AND (cost_pence IS NULL) AND (supplier IS NULL) AND (bulk_roll_id IS NULL) AND (exposures_per_cassette IS NULL) AND (metres_mm IS NULL) AND (counted_to IS NULL)))),
    CONSTRAINT ck_stock_movements_kind CHECK (kind IN ('purchase', 'bulk_load', 'given_away', 'adjustment', 'opening')),
    CONSTRAINT ck_stock_movements_opening_shape CHECK ((((kind)::text <> 'opening'::text) OR ((rolls > 0) AND (cost_pence IS NULL) AND (supplier IS NULL) AND (bulk_roll_id IS NULL) AND (exposures_per_cassette IS NULL) AND (metres_mm IS NULL) AND (counted_to IS NULL)))),
    CONSTRAINT ck_stock_movements_purchase_shape CHECK ((((kind)::text <> 'purchase'::text) OR ((rolls > 0) AND (cost_pence IS NOT NULL) AND (cost_pence >= 0) AND (bulk_roll_id IS NULL) AND (exposures_per_cassette IS NULL) AND (metres_mm IS NULL) AND (counted_to IS NULL)))),
    CONSTRAINT ck_stock_movements_rolls_non_zero CHECK ((rolls <> 0))
);

CREATE VIEW public.stock_levels AS
 SELECT film_id,
    format_id,
    (sum(rolls))::integer AS rolls
   FROM ( SELECT stock_movements.film_id,
            stock_movements.format_id,
            stock_movements.rolls
           FROM public.stock_movements
        UNION ALL
         SELECT rolls.film_id,
            rolls.format_id,
            -1
           FROM public.rolls
          WHERE rolls.counts_against_stock
        UNION ALL
         SELECT loaded_rolls.film_id,
            loaded_rolls.format_id,
            -1
           FROM public.loaded_rolls
          WHERE loaded_rolls.counts_against_stock) movements
  GROUP BY film_id, format_id;

CREATE TABLE public.users (
    email public.citext NOT NULL,
    name character varying NOT NULL,
    google_sub character varying NOT NULL,
    is_active boolean DEFAULT true NOT NULL,
    id uuid DEFAULT gen_random_uuid() NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    created_by uuid,
    updated_by uuid
);

ALTER TABLE ONLY public.audit_events
    ADD CONSTRAINT pk_audit_events PRIMARY KEY (id);

ALTER TABLE ONLY public.bulk_rolls
    ADD CONSTRAINT pk_bulk_rolls PRIMARY KEY (id);

ALTER TABLE ONLY public.cameras
    ADD CONSTRAINT pk_cameras PRIMARY KEY (id);

ALTER TABLE ONLY public.dev_time_refs
    ADD CONSTRAINT pk_dev_time_refs PRIMARY KEY (id);

ALTER TABLE ONLY public.developers
    ADD CONSTRAINT pk_developers PRIMARY KEY (id);

ALTER TABLE ONLY public.films
    ADD CONSTRAINT pk_films PRIMARY KEY (id);

ALTER TABLE ONLY public.filters
    ADD CONSTRAINT pk_filters PRIMARY KEY (id);

ALTER TABLE ONLY public.formats
    ADD CONSTRAINT pk_formats PRIMARY KEY (id);

ALTER TABLE ONLY public.import_ledger
    ADD CONSTRAINT pk_import_ledger PRIMARY KEY (id);

ALTER TABLE ONLY public.lenses
    ADD CONSTRAINT pk_lenses PRIMARY KEY (id);

ALTER TABLE ONLY public.loaded_rolls
    ADD CONSTRAINT pk_loaded_rolls PRIMARY KEY (id);

ALTER TABLE ONLY public.oauth_clients
    ADD CONSTRAINT pk_oauth_clients PRIMARY KEY (id);

ALTER TABLE ONLY public.oauth_codes
    ADD CONSTRAINT pk_oauth_codes PRIMARY KEY (id);

ALTER TABLE ONLY public.oauth_tokens
    ADD CONSTRAINT pk_oauth_tokens PRIMARY KEY (id);

ALTER TABLE ONLY public.personal_access_tokens
    ADD CONSTRAINT pk_personal_access_tokens PRIMARY KEY (id);

ALTER TABLE ONLY public.roll_lenses
    ADD CONSTRAINT pk_roll_lenses PRIMARY KEY (roll_id, lens_id);

ALTER TABLE ONLY public.rolls
    ADD CONSTRAINT pk_rolls PRIMARY KEY (id);

ALTER TABLE ONLY public.sessions
    ADD CONSTRAINT pk_sessions PRIMARY KEY (id);

ALTER TABLE ONLY public.settings
    ADD CONSTRAINT pk_settings PRIMARY KEY (id);

ALTER TABLE ONLY public.stock_movements
    ADD CONSTRAINT pk_stock_movements PRIMARY KEY (id);

ALTER TABLE ONLY public.users
    ADD CONSTRAINT pk_users PRIMARY KEY (id);

ALTER TABLE ONLY public.bulk_rolls
    ADD CONSTRAINT uq_bulk_rolls_label UNIQUE (label);

ALTER TABLE ONLY public.cameras
    ADD CONSTRAINT uq_cameras_name UNIQUE (name);

ALTER TABLE ONLY public.dev_time_refs
    ADD CONSTRAINT uq_dev_time_refs_film_id UNIQUE (film_id, ei, developer_id);

ALTER TABLE ONLY public.developers
    ADD CONSTRAINT uq_developers_name UNIQUE (name);

ALTER TABLE ONLY public.films
    ADD CONSTRAINT uq_films_name UNIQUE (name);

ALTER TABLE ONLY public.filters
    ADD CONSTRAINT uq_filters_name UNIQUE (name);

ALTER TABLE ONLY public.formats
    ADD CONSTRAINT uq_formats_name UNIQUE (name);

ALTER TABLE ONLY public.import_ledger
    ADD CONSTRAINT uq_import_ledger_tab UNIQUE (tab, fingerprint, occurrence);

ALTER TABLE ONLY public.lenses
    ADD CONSTRAINT uq_lenses_name UNIQUE (name);

ALTER TABLE ONLY public.oauth_codes
    ADD CONSTRAINT uq_oauth_codes_code_hash UNIQUE (code_hash);

ALTER TABLE ONLY public.oauth_tokens
    ADD CONSTRAINT uq_oauth_tokens_access_token_hash UNIQUE (access_token_hash);

ALTER TABLE ONLY public.oauth_tokens
    ADD CONSTRAINT uq_oauth_tokens_refresh_token_hash UNIQUE (refresh_token_hash);

ALTER TABLE ONLY public.personal_access_tokens
    ADD CONSTRAINT uq_personal_access_tokens_token_hash UNIQUE (token_hash);

ALTER TABLE ONLY public.roll_lenses
    ADD CONSTRAINT uq_roll_lenses_roll_id UNIQUE (roll_id, "position");

ALTER TABLE ONLY public.sessions
    ADD CONSTRAINT uq_sessions_token_hash UNIQUE (token_hash);

ALTER TABLE ONLY public.settings
    ADD CONSTRAINT uq_settings_singleton UNIQUE (singleton);

ALTER TABLE ONLY public.users
    ADD CONSTRAINT uq_users_email UNIQUE (email);

ALTER TABLE ONLY public.users
    ADD CONSTRAINT uq_users_google_sub UNIQUE (google_sub);

CREATE INDEX ix_audit_events_occurred_at ON public.audit_events USING btree (occurred_at);

CREATE INDEX ix_audit_events_user_id ON public.audit_events USING btree (user_id);

CREATE INDEX ix_loaded_rolls_camera_id ON public.loaded_rolls USING btree (camera_id);

CREATE INDEX ix_loaded_rolls_film_format ON public.loaded_rolls USING btree (film_id, format_id);

CREATE INDEX ix_oauth_codes_client_id ON public.oauth_codes USING btree (client_id);

CREATE INDEX ix_oauth_codes_user_id ON public.oauth_codes USING btree (user_id);

CREATE INDEX ix_oauth_tokens_client_id ON public.oauth_tokens USING btree (client_id);

CREATE INDEX ix_oauth_tokens_family_id ON public.oauth_tokens USING btree (family_id);

CREATE INDEX ix_oauth_tokens_user_id ON public.oauth_tokens USING btree (user_id);

CREATE INDEX ix_personal_access_tokens_user_id ON public.personal_access_tokens USING btree (user_id);

CREATE INDEX ix_roll_lenses_lens_id ON public.roll_lenses USING btree (lens_id);

CREATE INDEX ix_rolls_camera_dev_date ON public.rolls USING btree (camera_id, dev_date);

CREATE INDEX ix_rolls_dev_date ON public.rolls USING btree (dev_date);

CREATE INDEX ix_rolls_film_ei_developer ON public.rolls USING btree (film_id, ei, developer_id);

CREATE INDEX ix_sessions_user_id ON public.sessions USING btree (user_id);

CREATE INDEX ix_stock_movements_count_batch ON public.stock_movements USING btree (count_batch_id);

CREATE INDEX ix_stock_movements_film_format ON public.stock_movements USING btree (film_id, format_id);

CREATE INDEX ix_stock_movements_occurred_on ON public.stock_movements USING btree (occurred_on);

ALTER TABLE ONLY public.audit_events
    ADD CONSTRAINT fk_audit_events_user_id_users FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.bulk_rolls
    ADD CONSTRAINT fk_bulk_rolls_created_by_users FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.bulk_rolls
    ADD CONSTRAINT fk_bulk_rolls_film_id_films FOREIGN KEY (film_id) REFERENCES public.films(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.bulk_rolls
    ADD CONSTRAINT fk_bulk_rolls_updated_by_users FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.cameras
    ADD CONSTRAINT fk_cameras_created_by_users FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.cameras
    ADD CONSTRAINT fk_cameras_updated_by_users FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.dev_time_refs
    ADD CONSTRAINT fk_dev_time_refs_created_by_users FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.dev_time_refs
    ADD CONSTRAINT fk_dev_time_refs_developer_id_developers FOREIGN KEY (developer_id) REFERENCES public.developers(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.dev_time_refs
    ADD CONSTRAINT fk_dev_time_refs_film_id_films FOREIGN KEY (film_id) REFERENCES public.films(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.dev_time_refs
    ADD CONSTRAINT fk_dev_time_refs_updated_by_users FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.developers
    ADD CONSTRAINT fk_developers_created_by_users FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.developers
    ADD CONSTRAINT fk_developers_updated_by_users FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.films
    ADD CONSTRAINT fk_films_created_by_users FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.films
    ADD CONSTRAINT fk_films_updated_by_users FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.filters
    ADD CONSTRAINT fk_filters_created_by_users FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.filters
    ADD CONSTRAINT fk_filters_updated_by_users FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.formats
    ADD CONSTRAINT fk_formats_created_by_users FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.formats
    ADD CONSTRAINT fk_formats_updated_by_users FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.import_ledger
    ADD CONSTRAINT fk_import_ledger_created_by_users FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.import_ledger
    ADD CONSTRAINT fk_import_ledger_updated_by_users FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.lenses
    ADD CONSTRAINT fk_lenses_created_by_users FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.lenses
    ADD CONSTRAINT fk_lenses_updated_by_users FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.loaded_rolls
    ADD CONSTRAINT fk_loaded_rolls_camera_id_cameras FOREIGN KEY (camera_id) REFERENCES public.cameras(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.loaded_rolls
    ADD CONSTRAINT fk_loaded_rolls_created_by_users FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.loaded_rolls
    ADD CONSTRAINT fk_loaded_rolls_film_id_films FOREIGN KEY (film_id) REFERENCES public.films(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.loaded_rolls
    ADD CONSTRAINT fk_loaded_rolls_format_id_formats FOREIGN KEY (format_id) REFERENCES public.formats(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.loaded_rolls
    ADD CONSTRAINT fk_loaded_rolls_updated_by_users FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.oauth_codes
    ADD CONSTRAINT fk_oauth_codes_client_id_oauth_clients FOREIGN KEY (client_id) REFERENCES public.oauth_clients(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.oauth_codes
    ADD CONSTRAINT fk_oauth_codes_user_id_users FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.oauth_tokens
    ADD CONSTRAINT fk_oauth_tokens_client_id_oauth_clients FOREIGN KEY (client_id) REFERENCES public.oauth_clients(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.oauth_tokens
    ADD CONSTRAINT fk_oauth_tokens_user_id_users FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.personal_access_tokens
    ADD CONSTRAINT fk_personal_access_tokens_user_id_users FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.roll_lenses
    ADD CONSTRAINT fk_roll_lenses_lens_id_lenses FOREIGN KEY (lens_id) REFERENCES public.lenses(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.roll_lenses
    ADD CONSTRAINT fk_roll_lenses_roll_id_rolls FOREIGN KEY (roll_id) REFERENCES public.rolls(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.rolls
    ADD CONSTRAINT fk_rolls_camera_id_cameras FOREIGN KEY (camera_id) REFERENCES public.cameras(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.rolls
    ADD CONSTRAINT fk_rolls_created_by_users FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.rolls
    ADD CONSTRAINT fk_rolls_developer_id_developers FOREIGN KEY (developer_id) REFERENCES public.developers(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.rolls
    ADD CONSTRAINT fk_rolls_film_id_films FOREIGN KEY (film_id) REFERENCES public.films(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.rolls
    ADD CONSTRAINT fk_rolls_filter_id_filters FOREIGN KEY (filter_id) REFERENCES public.filters(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.rolls
    ADD CONSTRAINT fk_rolls_format_id_formats FOREIGN KEY (format_id) REFERENCES public.formats(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.rolls
    ADD CONSTRAINT fk_rolls_updated_by_users FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.sessions
    ADD CONSTRAINT fk_sessions_user_id_users FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.settings
    ADD CONSTRAINT fk_settings_created_by_users FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.settings
    ADD CONSTRAINT fk_settings_updated_by_users FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.stock_movements
    ADD CONSTRAINT fk_stock_movements_bulk_roll_id_bulk_rolls FOREIGN KEY (bulk_roll_id) REFERENCES public.bulk_rolls(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.stock_movements
    ADD CONSTRAINT fk_stock_movements_created_by_users FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.stock_movements
    ADD CONSTRAINT fk_stock_movements_film_id_films FOREIGN KEY (film_id) REFERENCES public.films(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.stock_movements
    ADD CONSTRAINT fk_stock_movements_format_id_formats FOREIGN KEY (format_id) REFERENCES public.formats(id) ON DELETE RESTRICT;

ALTER TABLE ONLY public.stock_movements
    ADD CONSTRAINT fk_stock_movements_updated_by_users FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.users
    ADD CONSTRAINT fk_users_created_by_users FOREIGN KEY (created_by) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.users
    ADD CONSTRAINT fk_users_updated_by_users FOREIGN KEY (updated_by) REFERENCES public.users(id) ON DELETE SET NULL;

INSERT INTO public.formats (name) VALUES ('35mm'), ('120'), ('110');

INSERT INTO public.settings DEFAULT VALUES;
