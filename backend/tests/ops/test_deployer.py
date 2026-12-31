"""Tests for ops/deploy/deployer.py with the network, git, docker and clock all faked."""

import importlib.util
import json
import os
import sys
from pathlib import Path
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[3]
spec = importlib.util.spec_from_file_location("deployer", ROOT / "ops" / "deploy" / "deployer.py")
assert spec and spec.loader
deployer = importlib.util.module_from_spec(spec)
sys.modules["deployer"] = deployer  # dataclasses look the module up by name
spec.loader.exec_module(deployer)

REQUIRED = ("backend", "frontend", "image", "skills")
SHA, OLD = "a" * 40, "b" * 40


def runs(**conclusions: Any) -> list[dict[str, Any]]:
    out = []
    for i, name in enumerate(REQUIRED):
        status, conclusion = conclusions.get(name, ("completed", "success"))
        out.append({"id": i, "name": name, "status": status, "conclusion": conclusion})
    return out


# ---------------------------------------------------------------- check_state


def test_all_required_checks_passed() -> None:
    assert deployer.check_state(runs(), REQUIRED) == ("passed", "")


def test_missing_check_is_pending() -> None:
    kind, detail = deployer.check_state(runs()[:3], REQUIRED)
    assert kind == "pending" and "skills" in detail


def test_running_check_is_pending() -> None:
    kind, _ = deployer.check_state(runs(image=("in_progress", None)), REQUIRED)
    assert kind == "pending"


def test_failed_check_is_failed_even_if_others_pending() -> None:
    kind, detail = deployer.check_state(
        runs(backend=("completed", "failure"), image=("in_progress", None)), REQUIRED
    )
    assert kind == "failed" and "backend" in detail


def test_newest_run_of_a_check_wins() -> None:
    older_failed = {"id": 99, "name": "backend", "status": "completed", "conclusion": "failure"}
    rerun = {"id": 100, "name": "backend", "status": "completed", "conclusion": "success"}
    assert deployer.check_state([older_failed, *runs()[1:], rerun], REQUIRED)[0] == "passed"


def test_unrelated_checks_are_ignored() -> None:
    extra = {"id": 50, "name": "codecov", "status": "completed", "conclusion": "failure"}
    assert deployer.check_state([*runs(), extra], REQUIRED)[0] == "passed"


# ---------------------------------------------------------------- decide


def latest(verified: bool = True) -> Any:
    return deployer.Latest(SHA, verified, "feat: thing")


def test_decide_deploys_a_new_verified_green_commit() -> None:
    assert deployer.decide(latest(), {}, ("passed", ""), True).action == "deploy"


def test_decide_skips_what_is_running() -> None:
    assert (
        deployer.decide(latest(), {"deployed_sha": SHA}, ("passed", ""), True).action == "current"
    )


def test_decide_does_not_retry_a_failed_commit() -> None:
    state = {"deployed_sha": OLD, "failed_sha": SHA}
    assert deployer.decide(latest(), state, ("passed", ""), True).action == "failed-before"


def test_decide_refuses_unverified_commits() -> None:
    assert deployer.decide(latest(False), {}, ("passed", ""), True).action == "unverified"
    assert deployer.decide(latest(False), {}, ("passed", ""), False).action == "deploy"


def test_decide_waits_for_pending_and_refuses_failed_checks() -> None:
    assert deployer.decide(latest(), {}, ("pending", "x"), True).action == "wait"
    assert deployer.decide(latest(), {}, ("failed", "x"), True).action == "checks-failed"


# ---------------------------------------------------------------- health_step


def step(state: dict[str, Any], ok: bool, now: float) -> tuple[dict[str, Any], str | None]:
    return deployer.health_step(state, ok, "app down", now, 2, 6 * 3600)


def test_one_failure_is_not_reported_two_are() -> None:
    state, message = step({}, False, 0)
    assert message is None
    state, message = step(state, False, 300)
    assert message == "Darkroom is DOWN: app down"


def test_no_repeat_until_the_interval_then_still_down() -> None:
    state, _ = step({}, False, 0)
    state, _ = step(state, False, 300)
    state, message = step(state, False, 600)
    assert message is None
    state, message = step(state, False, 300 + 6 * 3600)
    assert message == "Darkroom is STILL down: app down"


def test_recovery_is_reported_once_and_a_blip_is_silent() -> None:
    state, _ = step({}, False, 0)
    state, message = step(state, True, 300)
    assert message is None and state["health"]["failures"] == 0
    state, _ = step(state, False, 600)
    state, _ = step(state, False, 900)
    state, message = step(state, True, 1200)
    assert message == "Darkroom is back up."
    state, message = step(state, True, 1500)
    assert message is None


# ---------------------------------------------------------------- Deployer flow


class Fake:
    """Scripted world: GitHub, git, docker and Telegram."""

    def __init__(self, tmp_path: Path) -> None:
        self.sent: list[str] = []
        self.commands: list[list[str]] = []
        self.up_tags: list[str | None] = []  # APP_TAG at each `compose up`
        self.image_tags: list[str] = []  # builds kept on the host, by commit
        self.latest_is = ""  # the build that `darkroom-app:latest` names
        self.sha = SHA
        self.verified = True
        self.check_runs = runs()
        self.github_status = 200
        self.fail: set[str] = set()  # command keywords that exit non-zero
        self.healthy = True
        self.bad_shas: set[str] = set()  # commits whose containers never become healthy
        self.rust_shas: set[str] = set()  # commits whose image has the `darkroom` command
        self.current = ""
        # schema revision each commit ships, and what the database is at
        self.heads = {SHA: 12, OLD: 12}
        self.alembic: int | None = 12  # what each migration tool's version table says, if it exists
        self.sqlx: int | None = None
        self.public_ok = True
        self.ps_rows = [
            {"Service": "app", "State": "running"},
            {"Service": "db", "State": "running"},
        ]
        self.now = 1000.0
        self.config = deployer.Config(
            checkout=tmp_path / "repo",
            env_file=tmp_path / ".env",
            state_dir=tmp_path / "state",
            health_url="https://film.example/api/health",
            health_wait_seconds=10,
            telegram_token="123:SECRET",
            telegram_chat="42",
        )
        self.dump(age=3600)
        self.d = deployer.Deployer(
            self.config, self.http, self.run, self.clock, self.sleep, lambda m: None
        )

    def http(self, url: str, data: bytes | None) -> tuple[int, Any]:
        if url.startswith("https://api.telegram.org/"):
            self.sent.append(json.loads(data or b"{}")["text"])
            return 200, {"ok": True}
        if "check-runs" in url:
            return self.github_status, {"check_runs": self.check_runs}
        if url.startswith("https://api.github.com/"):
            body = {
                "sha": self.sha,
                "commit": {
                    "message": "feat: thing\n\nbody",
                    "verification": {"verified": self.verified},
                },
            }
            return self.github_status, body
        return (200, {"db": True}) if self.public_ok else (502, None)

    def run(self, cmd: list[str], env: dict[str, str]) -> tuple[int, str]:
        self.commands.append(cmd)
        if any(word in cmd for word in self.fail):
            return 1, "boom"
        if cmd[:3] == ["docker", "image", "ls"]:
            return 0, "\n".join(self.image_tags)
        if cmd[:3] == ["docker", "image", "inspect"]:
            return (0 if cmd[-1].rpartition(":")[2] in self.image_tags else 1), ""
        if cmd[:3] == ["docker", "image", "tag"]:
            self.latest_is = cmd[-2].rpartition(":")[2]
            assert cmd[-1] == "darkroom-app:latest"
            return 0, ""
        if cmd[:3] == ["docker", "image", "rm"]:
            self.image_tags.remove(cmd[-1].rpartition(":")[2])
            return 0, ""
        if "checkout" in cmd:
            self.current = cmd[-1]
        if "up" in cmd:
            self.up_tags.append(env.get("APP_TAG"))
        if "psql" in cmd:
            return 0, 'time="x" level=warning msg="noise"\n' + self.query(cmd[-1]) + "\n"
        rust = self.current in self.rust_shas
        if ("exec" in cmd or "run" in cmd) and "app" in cmd and ("darkroom" in cmd) != rust:
            return 127, "executable file not found in $PATH"
        if "downgrade" in cmd:
            self.alembic = int(cmd[-1])
        if "migrate" in cmd:
            self.sqlx = int(cmd[-1])
        head = self.heads[self.current] if self.current else self.revision()
        if "up" in cmd:  # start-up brings the database to the version the code knows
            if rust:
                self.sqlx = max(self.sqlx or 0, head)
            else:
                self.alembic = max(self.alembic or 0, head)
        if "exec" in cmd:
            # code cannot start on a schema newer than it knows
            unknown = self.revision() > head
            broken = self.current in self.bad_shas or unknown
            return (0 if self.healthy and not broken else 1), ""
        if "ps" in cmd:
            return 0, "\n".join(json.dumps(r) for r in self.ps_rows)
        if "rev-parse" in cmd:
            return 0, self.sha + "\n"
        return 0, ""

    def revision(self) -> int:
        return max(self.alembic or 0, self.sqlx or 0)

    def query(self, sql: str) -> str:
        if "pg_tables" in sql:
            tables = {"alembic_version": self.alembic, "_sqlx_migrations": self.sqlx}
            return "\n".join(name for name, version in tables.items() if version is not None)
        if "alembic_version" in sql:
            assert self.alembic is not None, "relation does not exist"
            return f"{self.alembic:04d}"
        assert self.sqlx is not None, "relation does not exist"
        if self.sqlx == 0 and "coalesce" not in sql:
            return ""  # max() of an empty table is null, which psql prints as nothing
        return str(self.sqlx)

    def dump(self, age: float, name: str = "darkroom-20261223.dump") -> Path:
        """A backup file written `age` seconds before now."""
        path = self.config.checkout / "backups" / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("x")
        os.utime(path, (self.now - age, self.now - age))
        return path

    def clock(self) -> float:
        return self.now

    def sleep(self, seconds: float) -> None:
        self.now += seconds

    def steps(self) -> list[str]:
        names = []
        for cmd in self.commands:
            if "checkout" in cmd:
                names.append("checkout " + cmd[-1][:1])
            elif "backup" in cmd:
                names.append("backup")
            elif "stop" in cmd:
                names.append("stop")
            elif "downgrade" in cmd:
                names.append("downgrade " + cmd[-1])
            elif "migrate" in cmd:
                names.append("migrate " + cmd[-1])
            elif "up" in cmd:
                names.append("up" if "--build" in cmd else "up (kept)")
        return names

    def state(self) -> dict[str, Any]:
        return self.d.load_state()


@pytest.fixture
def world(tmp_path: Path) -> Fake:
    return Fake(tmp_path)


def test_successful_deploy_backs_up_first_then_starts_and_records(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD})
    assert world.d.deploy() == 0
    assert world.steps() == ["checkout a", "backup", "up"]
    assert world.state()["deployed_sha"] == SHA
    assert world.sent[0].startswith("Darkroom: deploying aaaaaaa")
    assert world.sent[-1] == "Darkroom: deployed aaaaaaa and it is healthy."


def test_nothing_happens_when_already_deployed(world: Fake) -> None:
    world.d.save_state({"deployed_sha": SHA})
    assert world.d.deploy() == 0
    assert world.commands == [] and world.sent == []


def test_dry_run_changes_nothing(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD})
    assert world.d.deploy(dry_run=True) == 0
    assert world.commands == [] and world.sent == []
    assert world.state()["deployed_sha"] == OLD


def test_pending_checks_wait_silently(world: Fake) -> None:
    world.check_runs = runs(image=("in_progress", None))
    assert world.d.deploy() == 0
    assert world.commands == [] and world.sent == []


def test_failed_checks_are_reported_once_not_every_five_minutes(world: Fake) -> None:
    world.check_runs = runs(backend=("completed", "failure"))
    world.d.deploy()
    world.d.deploy()
    assert world.commands == []
    assert len(world.sent) == 1 and "NOT deploying aaaaaaa" in world.sent[0]


def test_unverified_commit_is_refused(world: Fake) -> None:
    world.verified = False
    world.d.deploy()
    assert world.commands == [] and "verified" in world.sent[0]


def test_failed_start_rolls_back_and_does_not_retry(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD})
    world.bad_shas = {SHA}  # the new version never becomes healthy, the old one is fine
    assert world.d.deploy() == 1
    assert world.steps() == ["checkout a", "backup", "up", "checkout b", "up"]
    state = world.state()
    assert state["failed_sha"] == SHA and state["deployed_sha"] == OLD
    assert (
        "FAILED" in world.sent[-1] and "Rolled back to bbbbbbb and it is healthy" in world.sent[-1]
    )
    world.commands.clear()
    world.d.deploy()  # same commit again: left alone
    assert world.commands == []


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
    before_rollback = checks[: next(i for i, c in enumerate(checks) if "python" in c) - 1]
    assert before_rollback and all("darkroom" in c for c in before_rollback)
    assert "Rolled back to bbbbbbb and it is healthy" in world.sent[-1]


def test_rollback_that_also_fails_says_so(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD})
    world.bad_shas = {SHA, OLD}
    world.d.deploy()
    assert "ALSO failed" in world.sent[-1]


def test_failure_with_nothing_to_roll_back_to(world: Fake) -> None:
    world.bad_shas = {SHA}
    world.d.deploy()
    assert "no earlier deploy" in world.sent[-1]


def migrating(world: Fake) -> None:
    """A release that adds migration 0013 and then fails its health check."""
    world.d.save_state({"deployed_sha": OLD})
    world.heads[SHA] = 13
    world.bad_shas = {SHA}


def test_rollback_downgrades_the_database_with_the_new_image_first(world: Fake) -> None:
    migrating(world)
    world.d.deploy()
    assert world.steps() == [
        "checkout a", "backup", "up", "stop", "migrate 12", "downgrade 0012", "checkout b", "up",
    ]  # fmt: skip
    assert world.alembic == 12
    assert "Rolled back to bbbbbbb and it is healthy" in world.sent[-1]
    assert "from 0013 to 0012" in world.sent[-1]


def test_switching_to_rust_and_back_never_downgrades(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD})
    world.alembic, world.heads = 14, {OLD: 14, SHA: 14}
    world.rust_shas, world.bad_shas = {SHA}, {SHA}
    world.d.deploy()
    assert (world.alembic, world.sqlx) == (14, 14)  # each tool recorded the same schema
    assert "stop" not in world.steps()
    assert "Rolled back to bbbbbbb and it is healthy" in world.sent[-1]


def test_a_failed_rust_migration_is_undone_by_the_rust_image(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD})
    world.alembic, world.sqlx, world.heads = 14, 14, {OLD: 14, SHA: 15}
    world.rust_shas, world.bad_shas = {OLD, SHA}, {SHA}
    world.d.deploy()
    assert world.sqlx == 14
    assert "migrate 14" in world.steps() and "downgrade 0014" not in world.steps()
    assert "from 0015 to 0014" in world.sent[-1]


def test_a_database_that_never_had_alembic_is_read(world: Fake) -> None:
    world.alembic, world.sqlx = None, 15
    assert world.d.db_revision() == 15


def test_an_empty_version_table_does_not_hide_the_other_one(world: Fake) -> None:
    world.alembic, world.sqlx = 14, 0  # a Rust start-up that stopped before its first migration
    assert world.d.db_revision() == 14


def test_a_database_with_no_version_table_has_no_revision(world: Fake) -> None:
    world.alembic = None
    assert world.d.db_revision() is None


def test_failed_downgrade_is_reported(world: Fake) -> None:
    migrating(world)
    world.fail = {"downgrade"}
    world.d.deploy()
    assert "downgrading the database from 0013 to 0012 FAILED" in world.sent[-1]
    assert "boom" in world.sent[-1] and "ALSO failed" in world.sent[-1]


def test_unreadable_revision_stops_the_deploy(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD})
    world.fail = {"psql"}
    assert world.d.deploy() == 1
    assert "up" not in world.steps()
    assert "database revision" in world.sent[-1] and "Nothing changed" in world.sent[-1]


def test_backup_failure_stops_before_touching_anything(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD})
    world.fail = {"backup"}
    assert world.d.deploy() == 1
    assert "up" not in world.steps()
    assert "backup failed" in world.sent[-1] and "Nothing changed" in world.sent[-1]
    assert world.state()["deployed_sha"] == OLD


def test_commit_not_on_branch_is_refused(world: Fake) -> None:
    world.fail = {"merge-base"}
    assert world.d.deploy() == 1
    assert world.steps() == []
    assert "not on origin/main" in world.sent[-1]


def test_github_outage_is_quiet(world: Fake) -> None:
    world.github_status = 503
    assert world.d.deploy() == 0
    assert world.commands == [] and world.sent == []


def test_public_url_failure_counts_as_unhealthy(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD})
    world.public_ok = False
    world.d.deploy()
    assert "public URL" in world.sent[-1]


def test_compose_is_told_the_commit(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD})
    world.bad_shas = {SHA}
    world.d.deploy()
    assert world.up_tags == [SHA, OLD]  # the new release, then the rollback


C, D, E = "c" * 40, "d" * 40, "e" * 40


def test_old_images_go_but_the_last_three_releases_stay(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD, "releases": [OLD, C, D]})
    world.image_tags = [SHA, OLD, C, D, E, "latest"]
    assert world.d.deploy() == 0
    assert world.image_tags == [SHA, OLD, C, "latest"]
    assert world.state()["releases"] == [SHA, OLD, C]
    # Everything else on the host belongs to other projects, so only our own leftovers go.
    [prune] = [c for c in world.commands if "prune" in c]
    assert "label=com.docker.compose.project=darkroom" in prune


def test_first_deploy_with_this_script_keeps_the_release_it_replaced(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD})  # state written before releases were recorded
    world.d.deploy()
    assert world.state()["releases"] == [SHA, OLD]


def test_rollback_starts_the_kept_build_without_building(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD, "releases": [OLD]})
    world.bad_shas, world.image_tags = {SHA}, [OLD]
    world.d.deploy()
    assert world.steps() == ["checkout a", "backup", "up", "checkout b", "up (kept)"]
    assert "Rolled back to bbbbbbb and it is healthy" in world.sent[-1]


def test_a_new_release_is_always_built(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD})
    world.image_tags = [SHA]  # left by an attempt that failed and is being retried
    world.d.deploy()
    assert world.steps() == ["checkout a", "backup", "up"]


def test_latest_names_the_last_healthy_release(world: Fake) -> None:
    """So that `docker compose up` by hand, without APP_TAG, starts what is deployed."""
    world.d.save_state({"deployed_sha": OLD})
    world.d.deploy()
    assert world.latest_is == SHA
    world.sha, world.bad_shas = C, {C}
    world.heads[C] = 12
    world.d.deploy()
    assert world.latest_is == SHA


def test_a_failed_clean_up_does_not_fail_the_deploy(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD})
    world.fail = {"image"}
    assert world.d.deploy() == 0
    assert world.sent[-1] == "Darkroom: deployed aaaaaaa and it is healthy."


def test_nothing_is_pruned_when_the_deploy_fails(world: Fake) -> None:
    world.d.save_state({"deployed_sha": OLD, "releases": [OLD]})
    world.bad_shas, world.image_tags = {SHA}, [SHA, OLD, E]
    world.d.deploy()
    assert world.image_tags == [SHA, OLD, E]
    assert world.state()["releases"] == [OLD]


def test_telegram_token_never_reaches_the_log(tmp_path: Path) -> None:
    logged: list[str] = []
    fake = Fake(tmp_path)
    fake.d.log = logged.append
    fake.d.notify("hello")
    fake.d.deploy()
    assert not any("SECRET" in line for line in logged)


def test_missing_telegram_config_does_not_crash(world: Fake) -> None:
    world.config.telegram_token = ""
    assert world.d.notify("x") is False
    assert world.sent == []


# ---------------------------------------------------------------- health command


def test_health_alerts_after_two_failures_then_recovers(world: Fake) -> None:
    world.ps_rows = [{"Service": "app", "State": "exited"}, {"Service": "db", "State": "running"}]
    assert world.d.health() == 1 and world.sent == []
    world.now += 300
    world.d.health()
    assert world.sent == ["Darkroom is DOWN: container not running: app (exited)"]
    world.ps_rows = [{"Service": "app", "State": "running"}, {"Service": "db", "State": "running"}]
    world.now += 300
    assert world.d.health() == 0
    assert world.sent[-1] == "Darkroom is back up."


def test_health_checks_the_app_and_the_public_url(world: Fake) -> None:
    world.healthy = False
    world.d.health()
    world.d.health()
    assert "app container health check failed" in world.sent[0]


def test_adopt_records_the_running_commit(world: Fake) -> None:
    assert world.d.adopt() == 0
    assert world.state()["deployed_sha"] == SHA


def test_health_alert_says_why_compose_ps_failed(world: Fake) -> None:
    world.fail = {"ps"}
    world.d.health()
    world.d.health()
    assert world.sent == ["Darkroom is DOWN: docker compose ps failed: boom"]


# ---------------------------------------------------------------- backup age

HOUR = 3600


def test_a_recent_backup_is_quiet(world: Fake) -> None:
    world.dump(age=35 * HOUR)  # the older of two does not matter
    world.d.health()
    assert world.sent == []


def test_stale_backup_is_reported_once_then_repeats_then_recovers(world: Fake) -> None:
    world.dump(age=37 * HOUR)
    assert world.d.health() == 0  # the app itself is fine
    assert world.sent == ["Darkroom: the newest database backup is 37 hours old."]
    world.now += 300
    world.d.health()
    assert len(world.sent) == 1
    world.now += 6 * HOUR
    world.d.health()
    assert len(world.sent) == 2
    world.dump(age=0, name="darkroom-20261224.dump")
    world.d.health()
    world.d.health()
    assert world.sent[2:] == ["Darkroom: database backups are up to date again."]


def test_no_backup_at_all_is_reported(world: Fake) -> None:
    for path in (world.config.checkout / "backups").iterdir():
        path.unlink()
    world.d.health()
    assert world.sent == ["Darkroom: there is no database backup."]


def test_backup_and_outage_are_reported_separately(world: Fake) -> None:
    world.dump(age=40 * HOUR)
    world.healthy = False
    world.d.health()
    world.d.health()
    assert [m.split(":")[0] for m in world.sent] == ["Darkroom", "Darkroom is DOWN"]
