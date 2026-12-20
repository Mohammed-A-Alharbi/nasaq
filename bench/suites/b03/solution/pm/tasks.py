"""Tasks inside projects."""


class Tasks:
    """Tasks in memory."""

    def __init__(self):
        self._rows = {}

    def add(self, project_id, title):
        if not title or not title.strip():
            raise ValueError("task title is blank")
        task_id = len(self._rows) + 1
        self._rows[task_id] = {"id": task_id, "project_id": project_id, "title": title, "done": False}
        return task_id

    def get(self, task_id):
        return dict(self._rows[task_id])

    def complete(self, task_id):
        self._rows[task_id]["done"] = True

    def list_for(self, project_id):
        return [dict(r) for r in self._rows.values() if r["project_id"] == project_id]
