"""Projects owned by users."""


class Projects:
    """Projects in memory."""

    def __init__(self):
        self._rows = {}

    def create(self, owner_id, name):
        if not name or not name.strip():
            raise ValueError("project name is blank")
        project_id = len(self._rows) + 1
        self._rows[project_id] = {"id": project_id, "owner_id": owner_id, "name": name, "archived": False}
        return project_id

    def get(self, project_id):
        return dict(self._rows[project_id])

    def list_for(self, owner_id):
        return [dict(r) for r in self._rows.values() if r["owner_id"] == owner_id and not r["archived"]]

    def archive(self, project_id):
        self._rows[project_id]["archived"] = True
