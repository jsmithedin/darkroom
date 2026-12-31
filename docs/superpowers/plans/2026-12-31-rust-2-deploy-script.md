# Rust Move, Release 2: Deploy Script Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The NUC's deploy script can start, check and undo both a Python and a Rust release, and can roll back without building.

**Architecture:** The NUC builds the image and tags it with its commit. The deploy script tells Compose which commit it is on (`APP_TAG`), asks the app for its health in a way both backends answer, and compares database revisions as numbers. It is released while the app is still Python, because a running deploy uses the script it started with.

**Tech Stack:** Python 3.10+ standard library, Docker Compose, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-31-rust-backend-design.md`, section "Deployment". Issues: #133 (pruning, log rotation), #131 (pinned build inputs, in part).

## Global Constraints

- `ops/deploy/deployer.py` stays standard library only, Python 3.10 or newer.
- Image name: `<compose project>-app`, so `darkroom-app` on the NUC. Tags: the full commit SHA, and `latest` for the last healthy release.
- Nothing is published (the owner's decision, 2026-12-31).
- The CI job names stay `backend`, `frontend`, `image`, `skills`. No self-hosted runner.
- Never remove an image that belongs to another project on the NUC.

## Review Focus

1. A rollback while the app is down must not wait for a build: the previous build is kept and started as it is. Pinned in Task 3.
2. Clean-up fails after a healthy deploy: the deploy still counts as a success. Pinned in Task 3.
3. A Rust release fails and is rolled back to Python: the two version tables name the same revision differently (`14` and `0014`), and no downgrade may run. Pinned in Task 2.
4. The app is unhealthy, not missing the command: the script must not fall back to the Python probe and hide it. Pinned in Task 1.
5. A person runs `docker compose` by hand without `APP_TAG`: it must still work. It must also start the release that is deployed. Pinned in Task 3 (`latest` names the last healthy release).

---

### Task 1: A health check both backends answer

**Files:** Modify `ops/deploy/deployer.py`; Test `backend/tests/ops/test_deployer.py`

**Interfaces:**
- Produces: `Deployer.in_app(*rust: str, python: list[str]) -> tuple[int, str]`, which runs `darkroom <rust>` in the running app container and runs `python` instead only when the first exits 126 or 127 (command not found; checked on the NUC on 2026-12-31: Docker returns 127).
- Produces: `Fake.rust_shas: set[str]`, the commits whose image has the `darkroom` command.

- [x] **Step 1:** Write the failing tests. In `Fake.run`, an `exec` of `darkroom` returns `(127, "not found")` unless `self.current in self.rust_shas`, and an `exec` of `python` returns `(127, "not found")` when it is.

```python
def test_a_rust_release_is_checked_with_its_own_command(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD})
    world.rust_shas = {SHA}
    assert world.d.deploy() == 0
    assert world.state()["deployed_sha"] == SHA


def test_an_unhealthy_rust_release_does_not_fall_back_to_the_python_check(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD})
    world.rust_shas, world.bad_shas = {SHA}, {SHA}
    world.d.deploy()
    checks = [c for c in world.commands if "exec" in c and "psql" not in c]
    before_rollback = checks[: next(i for i, c in enumerate(checks) if "python" in c)]
    assert before_rollback and all("darkroom" in c for c in before_rollback)
    assert "Rolled back to bbbbbbb and it is healthy" in world.sent[-1]
```

- [x] **Step 2:** Run `uv run pytest backend/tests/ops -q`. Expected: the new tests FAIL.
- [x] **Step 3:** Add `in_app` and use it in `app_healthy` (`darkroom healthcheck`, else the existing Python probe).
- [x] **Step 4:** Run the tests. Expected: PASS.
- [x] **Step 5:** Commit: `feat(deploy): check health with the app's own command when it has one`

### Task 2: Database revisions as numbers

**Files:** as Task 1

**Interfaces:**
- Produces: `Deployer.db_revision() -> int | None`: the highest of `alembic_version.version_num` and `max(version) where success` in `_sqlx_migrations`, reading only the tables that exist; `None` if neither can be read.
- Produces: `Deployer.downgrade(revision: int) -> tuple[bool, str]`: `darkroom migrate --to <n>` in a one-off container, else `alembic downgrade <n as four digits>` on exit 126 or 127.
- Messages show four digits (`0013`), as now.

- [x] **Step 1:** Write the failing tests. `Fake` holds the database as `alembic: str | None` and `sqlx: int | None` in place of `db_rev`, and answers the table lookup and the two version queries.

```python
def test_switching_to_rust_and_back_never_downgrades(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD})
    world.alembic, world.heads = "0014", {OLD: 14, SHA: 14}
    world.rust_shas, world.bad_shas = {SHA}, {SHA}  # start-up records _sqlx_migrations = 14
    world.d.deploy()
    assert world.sqlx == 14
    assert "stop" not in world.steps()
    assert "Rolled back to bbbbbbb and it is healthy" in world.sent[-1]


def test_a_failed_rust_migration_is_undone_by_the_rust_image(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD})
    world.alembic, world.sqlx, world.heads = "0014", 14, {OLD: 14, SHA: 15}
    world.rust_shas, world.bad_shas = {OLD, SHA}, {SHA}
    world.d.deploy()
    assert world.sqlx == 14
    assert "from 0015 to 0014" in world.sent[-1]


def test_a_database_without_alembic_is_read(world: Fake) -> None:
    world.alembic, world.sqlx = None, 15
    assert world.d.db_revision() == 15
```

- [x] **Step 2:** Run them. Expected: FAIL. **Step 3:** Implement. **Step 4:** Run the whole `ops` folder. Expected: PASS, with the existing downgrade tests unchanged in meaning.
- [x] **Step 5:** Run the new queries read-only against the live database. Expected: `14`.
- [x] **Step 6:** Commit: `feat(deploy): compare database revisions across both migration tools`

### Task 3: Tell Compose the commit, and prune

**Files:** as Task 1, plus `compose.yaml` (log limits only)

**Interfaces:**
- Produces: `Deployer.tag: str`, set by `checkout_sha`; `compose()` passes it as `APP_TAG` when set. `compose.yaml` has both `build: .` and `image: ${COMPOSE_PROJECT_NAME}-app:${APP_TAG:-latest}`.
- Produces: `Deployer.build_and_start(reuse: bool = False)`: a rollback passes `reuse=True` and runs `up --no-build` when the commit's build is on the NUC. A new release is always built.
- Produces: state key `releases: list[str]` (newest first, at most three) and `Deployer.tidy_images(keep: list[str]) -> None`.

- [x] **Step 1:** Write the failing tests:
  - `test_compose_is_told_the_commit`: during a deploy that rolls back, the first `up` has `APP_TAG == SHA` and the second `APP_TAG == OLD`.
  - `test_old_images_go_but_the_last_three_releases_stay`: state `releases` is `[OLD, "c"*40, "d"*40]`, the NUC lists those tags plus `latest` and `"e"*40`; after a healthy deploy `d` and `e` are removed, and nothing else is.
  - `test_a_failed_clean_up_does_not_fail_the_deploy`: every `docker image` command exits 1; the deploy returns 0 and says it is healthy.
  - `test_nothing_is_pruned_when_the_deploy_fails`.
  - `test_rollback_starts_the_kept_build_without_building`, `test_a_new_release_is_always_built`, `test_latest_names_the_last_healthy_release`.
- [x] **Step 2:** Run them. Expected: FAIL.
- [x] **Step 3:** Implement. After a healthy deploy only: tag the build `latest`, remove commit tags outside `keep`, then `docker image prune -f --filter label=com.docker.compose.project=<project>`. Errors are logged, never raised. The shared build cache is left alone, because other projects on the NUC use it.
- [x] **Step 4:** Add `logging: {driver: json-file, options: {max-size: "10m", max-file: "3"}}` to the three services through one YAML anchor.
- [x] **Step 5:** Run the tests and `docker compose --env-file .env.example config -q`. Expected: PASS, no output. Then try build, rollback and pruning with real Docker in a scratch project.
- [x] **Step 6:** Commit: `feat(deploy): keep the last three images and rotate container logs`

### Task 4: Pin build inputs and release

**Files:** Modify `Dockerfile` (pin `uv` to a version), `.github/dependabot.yml` (`/ops/backup`), `ops/deploy/README.md`, `README.md`, `CLAUDE.md`, `docs/notes/repo-protection-and-testing.md`

- [x] **Step 1:** Pin `uv` through a named stage so Dependabot can update it, and add `/ops/backup` to Dependabot without Postgres major versions.
- [x] **Step 2:** Update the docs. Run `actionlint`. Expected: no output.
- [ ] **Step 3:** Merge with the owner's go-ahead (`Closes #133`, `Refs #131`). The old script deploys it, and the database container restarts once because its logging settings change.
- [ ] **Step 4:** Check the live app. The next deploy is the first by the new script: afterwards `docker image ls darkroom-app` lists its commit and `latest`.
