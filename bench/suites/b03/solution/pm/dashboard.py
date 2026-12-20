"""A summary of a user's projects and tasks."""


def summary(projects, tasks, owner_id):
    """Counts for the owner's active projects and their tasks."""
    owned = projects.list_for(owner_id)
    all_tasks = [t for p in owned for t in tasks.list_for(p["id"])]
    done = sum(1 for t in all_tasks if t["done"])
    return {"projects": len(owned), "tasks": len(all_tasks), "done": done, "open": len(all_tasks) - done}
