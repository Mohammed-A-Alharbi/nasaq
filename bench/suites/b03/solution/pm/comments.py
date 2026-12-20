"""Comments on tasks."""

MAX_LENGTH = 500


class Comments:
    """Comments in memory, in the order they were added."""

    def __init__(self):
        self._rows = []

    def add(self, task_id, author_id, text):
        if not text or not text.strip() or len(text) > MAX_LENGTH:
            raise ValueError(f"a comment has 1 to {MAX_LENGTH} characters")
        comment_id = len(self._rows) + 1
        self._rows.append({"id": comment_id, "task_id": task_id, "author_id": author_id, "text": text})
        return comment_id

    def list_for(self, task_id):
        return [dict(r) for r in self._rows if r["task_id"] == task_id]
