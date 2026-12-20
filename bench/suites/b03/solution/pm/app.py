"""Wires the modules together: create_app()."""

from pm import dashboard
from pm.auth import Auth
from pm.comments import Comments
from pm.notifications import Notifications
from pm.projects import Projects
from pm.tasks import Tasks


class App:
    """One instance of every module, plus the actions that span them."""

    def __init__(self):
        self.auth = Auth()
        self.projects = Projects()
        self.tasks = Tasks()
        self.comments = Comments()
        self.notifications = Notifications()

    def summary(self, owner_id):
        return dashboard.summary(self.projects, self.tasks, owner_id)

    def comment(self, token, task_id, text):
        author = self.auth.user_for(token)
        if author is None:
            raise PermissionError("invalid token")
        task = self.tasks.get(task_id)
        comment_id = self.comments.add(task_id, author, text)
        owner = self.projects.get(task["project_id"])["owner_id"]
        if owner != author:
            self.notifications.notify(owner, f"New comment on {task['title']}")
        return comment_id


def create_app():
    """A new, empty app."""
    return App()
