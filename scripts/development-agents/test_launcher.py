"""Local approval, recovery and lifecycle checks. No Docker or model login required."""

import json
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

import deploy
import launch
import runtime
import source
import workspace


class LauncherTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        with patch("runtime.images", return_value={}):
            self.state = runtime.assignment("a" * 40, "codex")
        self.state.update(
            phase="prepared",
            used=False,
            scope=launch.SCOPE,
            handover="Read only",
            checkpoint="clean",
            minutes=1,
            channel="ch",
            stream="sub",
            owner="owner",
            identity="agent",
        )

    def test_record_roundtrip_and_version(self):
        runtime.save(self.root, self.state)
        self.assertEqual(runtime.load(self.root), self.state)
        runtime.save(self.root, {**self.state, "version": 2})
        with self.assertRaisesRegex(RuntimeError, "version"):
            runtime.load(self.root)

    def test_one_session(self):
        with (
            runtime.locked(self.root),
            self.assertRaises(BlockingIOError),
            runtime.locked(self.root),
        ):
            self.fail("Second writer acquired the lock")

    def test_approval_is_not_reusable(self):
        with self.assertRaisesRegex(RuntimeError, "unused approval"):
            launch.supervise(self.root, {**self.state, "used": True})

    def test_patch_stages_offline_and_records_tree(self):
        with (
            patch("runtime.mount", return_value="work"),
            patch("runtime.container", return_value="b" * 40) as stage,
        ):
            runtime.stage_patch(self.state, b"reviewed diff")
        self.assertIn("--network=none", stage.call_args.args)
        self.assertEqual(stage.call_args.kwargs["data"], b"reviewed diff")
        self.assertEqual(self.state["tree"], "b" * 40)
        self.assertEqual(self.state["base"], "a" * 40)

    def test_invalid_patch_size(self):
        for data in (b"", b"x" * (2 * 1024 * 1024 + 1)):
            with self.assertRaisesRegex(RuntimeError, "public diff"):
                runtime.stage_patch(self.state, data)

    def test_changed_provider_scope(self):
        with self.assertRaisesRegex(RuntimeError, "scope"):
            launch.supervise(self.root, {**self.state, "destinations": ["other"]})

    def test_changed_checkpoint(self):
        with (
            patch("launch.checkpoint", return_value="dirty"),
            self.assertRaisesRegex(RuntimeError, "Checkout changed"),
        ):
            launch.supervise(self.root, self.state)

    def test_cancel_and_expiry_interrupt_active_job(self):
        job = Mock()
        job.poll.return_value = None
        for remaining in (-1, 30):
            if remaining > 0:
                (self.root / "cancel").touch()
            self.state["run_deadline"] = time.time() + remaining
            with self.assertRaisesRegex(RuntimeError, "Cancelled"):
                launch.monitor(job, self.root, self.state)

    def test_missing_membership_interrupts_active_job(self):
        job = Mock()
        job.poll.return_value = None
        self.state["run_deadline"] = time.time() + 30
        with (
            patch("participant.membership", return_value=False),
            self.assertRaisesRegex(RuntimeError, "grant"),
        ):
            launch.monitor(job, self.root, self.state)

    def test_interruption_consumes_approval_and_stops_assignment(self):
        with (
            patch("launch.checkpoint", return_value="clean"),
            patch("launch.verify"),
            patch("launch.dev"),
            patch("launch.probe", return_value="ready"),
            patch("launch.relay", side_effect=RuntimeError("lost relay")),
            patch("launch.stop") as stop,
        ):
            with self.assertRaisesRegex(RuntimeError, "lost relay"):
                launch.supervise(self.root, self.state)
            stop.assert_called_once()
        record = runtime.load(self.root)
        self.assertTrue(record["used"])
        self.assertEqual(record["phase"], "interrupted")

    def test_missing_or_replaced_volume(self):
        with (
            patch("runtime.docker", return_value=json.dumps([{"Labels": {}}])),
            self.assertRaisesRegex(RuntimeError, "resource"),
        ):
            runtime.mount(self.state, "work")

    def test_source_pages_only_indexed_regular_files(self):
        with patch(
            "source.git", return_value=b"100644 blob abc\tdoc\0" + b"120000 blob def\tlink\0"
        ):
            index = source.files(self.state["base"])
        self.assertEqual(index, {"doc": "abc"})
        with patch("source.git", side_effect=[b"16001", b"a" * 16001]):
            page = source.read(index, {"path": "doc", "offset": 16000})
        self.assertEqual(page, {"text": "a", "next": None})
        for path in ("link", ".git/config", "../private"):
            with self.assertRaises(KeyError):
                source.read(index, {"path": path})

    def test_default_codex_profile(self):
        command = launch.host_command(self.state)
        self.assertIn("read-only", command)
        self.assertEqual(command[command.index("--disable") + 1], "apps")
        self.assertIn('web_search="disabled"', command)

    def test_workspace_has_its_own_commands(self):
        self.state["sandbox"] = "workspace-write"
        self.assertIn("read-only", launch.host_command(self.state))
        self.assertIn("run_in_workspace", launch.instructions(self.state))
        self.assertIn("No remote push", launch.instructions(self.state))
        self.assertNotIn("run_in_workspace", launch.instructions({"base": "abc"}))
        for seconds in (0, 1501, True):
            with self.assertRaises(ValueError):
                workspace.execute({"command": "true", "seconds": seconds})

    def test_key_is_durable_and_missing_half_is_not_replaced(self):
        key = self.root / "deploy" / "id_ed25519"
        with patch.object(deploy, "KEY", key):
            info = deploy.key_info(create=True)
            self.assertEqual(info, deploy.key_info(create=True))
            public = key.with_suffix(".pub")
            public.unlink()
            with self.assertRaisesRegex(RuntimeError, "Missing"):
                deploy.key_info(create=True)
            self.assertFalse(public.exists())

    def test_registration_is_idempotent(self):
        key = "ssh-ed25519 public"
        existing = {"key": key, "title": deploy.TITLE, "read_only": False}
        with patch("deploy.run", return_value=json.dumps([[existing]])) as gh:
            deploy.register(key + " label")
            self.assertEqual(gh.call_count, 1)
            with self.assertRaisesRegex(RuntimeError, "different"):
                deploy.register("ssh-ed25519 other")

    def test_branch_push_requires_authorisation_and_fixed_branch(self):
        head = "b" * 40
        with self.assertRaisesRegex(RuntimeError, "approval"):
            deploy.push(self.state, head, b"bundle")
        self.state.update(push_approved=True, fixture=True)
        with self.assertRaisesRegex(RuntimeError, "approval"):
            deploy.push(self.state, head, b"bundle")
        self.state.update(fixture=False, branch="master")
        with self.assertRaisesRegex(RuntimeError, "branch"):
            deploy.push(self.state, head, b"bundle")

    def test_dirty_checkout_is_never_published(self):
        with (
            patch("deploy.worker", side_effect=[self.state["branch"], " M file"]),
            self.assertRaisesRegex(RuntimeError, "Uncommitted"),
        ):
            deploy.publication(self.state)

    def test_uncertain_delivery_records_commit_for_review(self):
        head = "b" * 40
        self.state["run_deadline"] = time.time() + 100
        with (
            patch("deploy.publication", return_value=(head, b"bundle")),
            patch("launch.verify"),
            patch("deploy.push", side_effect=RuntimeError("interrupted")),
            self.assertRaisesRegex(RuntimeError, "interrupted"),
        ):
            launch.publish(self.root, self.state)
        record = runtime.load(self.root)
        self.assertEqual(record["delivery"], "pending")
        self.assertEqual(record["commit"], head)


if __name__ == "__main__":
    unittest.main()
