# Rust Move, Release 2: Deploy Script and Image Publishing Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The NUC runs the image CI tested, and its deploy script can start, check and undo both a Python and a Rust release.

**Architecture:** CI publishes one image per commit on `main`. The deploy script tells Compose which commit it is on (`APP_TAG`), asks the app for its health in a way both backends answer, and compares database revisions as numbers. It is released while the app is still Python, because a running deploy uses the script it started with.

**Tech Stack:** Python 3.10+ standard library, Docker Compose, GitHub Actions, GitHub Container Registry.

**Spec:** `docs/superpowers/specs/2026-12-31-rust-backend-design.md`, section "Deployment". Issues: #133 (pruning, log rotation), #131 (pinned build inputs, in part).

## Global Constraints

- `ops/deploy/deployer.py` stays standard library only, Python 3.10 or newer.
- Image name: `ghcr.io/jsmithedin/darkroom`. Tags: the full commit SHA, and `latest`.
- Only the `image` job gets `packages: write`, and it publishes only on a push to `main`, after its checks pass.
- The CI job names stay `backend`, `frontend`, `image`, `skills`. No self-hosted runner.
- Never remove an image that belongs to another project on the NUC.
- **Two pull requests.** The first (Tasks 1 to 4) keeps `build: .` in `compose.yaml`, because the old script deploys it and the package is still private. The second (Task 5) names the image.

## Review Focus

1. The registry is unreachable during a rollback: the previous image is still on the NUC, so the rollback must not need a download. Pinned in Task 3 (the last three releases are kept).
2. Clean-up fails after a healthy deploy: the deploy still counts as a success. Pinned in Task 3.
3. A Rust release fails and is rolled back to Python: the two version tables name the same revision differently (`14` and `0014`), and no downgrade may run. Pinned in Task 2.
4. The app is unhealthy, not missing the command: the script must not fall back to the Python probe and hide it. Pinned in Task 1.
5. A person runs `docker compose` by hand without `APP_TAG`: it must still work. Pinned in Task 5 (`latest` is the default).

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
- Produces: `Deployer.tag: str`, set by `checkout_sha`; `compose()` passes it as `APP_TAG` when set. `up -d --build` then builds services that have `build:` and downloads an image only when the NUC lacks it, so the script needs no pull step.
- Produces: state key `releases: list[str]` (newest first, at most three) and `Deployer.prune(keep: list[str]) -> None`.

- [x] **Step 1:** Write the failing tests:
  - `test_compose_is_told_the_commit`: during a deploy that rolls back, the first `up` has `APP_TAG == SHA` and the second `APP_TAG == OLD`.
  - `test_old_images_go_but_the_last_three_releases_stay`: state `releases` is `[OLD, "c"*40, "d"*40]`, the NUC lists those tags plus `latest` and `"e"*40`; after a healthy deploy `d` and `e` are removed, and nothing else is.
  - `test_a_failed_clean_up_does_not_fail_the_deploy`: every `docker image` command exits 1; the deploy returns 0 and says it is healthy.
  - `test_nothing_is_pruned_when_the_deploy_fails`.
- [x] **Step 2:** Run them. Expected: FAIL.
- [x] **Step 3:** Implement. After a healthy deploy only: remove `ghcr.io/jsmithedin/darkroom` tags outside `keep` and `latest`, then `docker image prune -f --filter label=com.docker.compose.project=<project>`. Errors are logged, never raised. The shared build cache is left alone, because other projects on the NUC use it; it stops growing once the image is downloaded.
- [x] **Step 4:** Add `logging: {driver: json-file, options: {max-size: "10m", max-file: "3"}}` to the three services through one YAML anchor.
- [x] **Step 5:** Run the tests and `docker compose --env-file .env.example config -q`. Expected: PASS, no output.
- [x] **Step 6:** Commit: `feat(deploy): keep the last three images and rotate container logs`

### Task 4: Publish the image from CI, and release the script

**Files:** Modify `.github/workflows/ci.yml`, `Dockerfile` (pin `uv` to a version), `.github/dependabot.yml` (`/ops/backup`), `ops/deploy/README.md`, `CLAUDE.md`, `docs/notes/repo-protection-and-testing.md`

- [ ] **Step 1:** In the `image` job add `permissions: {contents: read, packages: write}` and, as the last steps and only when `github.event_name == 'push' && github.ref == 'refs/heads/main'`: log in to `ghcr.io` with `GITHUB_TOKEN`, tag the already tested `darkroom-ci:latest` as `ghcr.io/jsmithedin/darkroom:${{ github.sha }}` and `:latest`, and push both. Push the tested image, not a second build.
- [ ] **Step 2:** Label the image `org.opencontainers.image.source=https://github.com/jsmithedin/darkroom`, so GitHub links the package to the repository.
- [ ] **Step 3:** `concurrency.cancel-in-progress` must not cancel a publish: make it `${{ github.event_name == 'pull_request' }}`.
- [ ] **Step 4:** Run `actionlint`. Expected: no output.
- [ ] **Step 5:** Update the docs, open the pull request (`Closes #133`, `Refs #131`), merge with the owner's go-ahead, and check the live app. Expected: the old script deploys it by building, as today.
- [ ] **Step 6 (owner):** Make the `darkroom` package public in GitHub's package settings. Then `docker manifest inspect ghcr.io/jsmithedin/darkroom:<sha>` works on the NUC without signing in.

### Task 5: Run the published image

**Files:** Modify `compose.yaml`, `.github/workflows/ci.yml` (the compose check), `README.md`, `ops/deploy/README.md`, `CLAUDE.md`

- [ ] **Step 1:** Replace `build: .` in `app` with `image: ghcr.io/jsmithedin/darkroom:${APP_TAG:-latest}`. For local builds the README gives `docker build -t ghcr.io/jsmithedin/darkroom:latest .`.
- [ ] **Step 2:** `docker compose --env-file .env.example config --images` lists the image with `latest`, and with `APP_TAG=abc` lists `:abc`.
- [ ] **Step 3:** Commit `feat: run the image CI tested`, open the pull request, merge with the owner's go-ahead.
- [ ] **Step 4:** Check the live app, and that `docker inspect darkroom-app-1 --format '{{.Config.Image}}'` names the merged commit. This proves the download path with Python before Rust depends on it.
