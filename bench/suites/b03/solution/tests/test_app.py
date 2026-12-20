import unittest

from pm.app import create_app


class AppTest(unittest.TestCase):
    def setUp(self):
        self.app = create_app()
        self.ada = self.app.auth.register("ada", "s3cret-pass")
        self.bob = self.app.auth.register("bob", "another-pass")
        self.project = self.app.projects.create(self.ada, "Launch")
        self.task = self.app.tasks.add(self.project, "Plan")

    def test_summary(self):
        self.app.tasks.add(self.project, "Ship")
        self.app.tasks.complete(self.task)
        self.assertEqual(self.app.summary(self.ada), {"projects": 1, "tasks": 2, "done": 1, "open": 1})

    def test_comment_notifies_owner(self):
        token = self.app.auth.login("bob", "another-pass")
        self.app.comment(token, self.task, "Looks good")
        self.assertEqual(self.app.notifications.inbox(self.ada), ["New comment on Plan"])

    def test_comment_needs_a_valid_token(self):
        with self.assertRaises(PermissionError):
            self.app.comment("nope", self.task, "hi")

    def test_login_rejects_wrong_password(self):
        with self.assertRaises(PermissionError):
            self.app.auth.login("ada", "wrong-pass")


if __name__ == "__main__":
    unittest.main()
