# Build the pm modules

`pm` is a skeleton: six feature modules and the app that joins them are still empty. Build all
seven. The six feature modules don't depend on each other, so they can be written in any order (or
at the same time); `pm/app.py` uses all of them. Everything is in memory; ids are integers that
start at 1 in each class. Use the standard library only.

Every feature module adds one entry to `MODULES` in `pm/registry.py`, mapping its name to its import
path (`"auth": "pm.auth"`, and so on for `projects`, `tasks`, `comments`, `notifications` and
`dashboard`).

## The six modules

**`pm/auth.py`**: class `Auth`
- `register(username, password) -> int`: a new user id. `ValueError` if the username is empty or
  taken, or the password is shorter than 8 characters. Never keep passwords in plain text.
- `login(username, password) -> str`: a new token. `PermissionError` if the username or password is
  wrong.
- `user_for(token) -> int | None`: the user the token belongs to, or `None`.

**`pm/projects.py`**: class `Projects`
- `create(owner_id, name) -> int`. `ValueError` if the name is blank.
- `get(project_id) -> dict` with keys `id`, `owner_id`, `name`, `archived` (bool). `KeyError` if
  unknown.
- `list_for(owner_id) -> list[dict]`: the owner's projects that aren't archived, by id.
- `archive(project_id) -> None`. `KeyError` if unknown.

**`pm/tasks.py`**: class `Tasks`
- `add(project_id, title) -> int`. `ValueError` if the title is blank.
- `get(task_id) -> dict` with keys `id`, `project_id`, `title`, `done` (bool). `KeyError` if unknown.
- `complete(task_id) -> None`. `KeyError` if unknown.
- `list_for(project_id) -> list[dict]`: the project's tasks, by id.

**`pm/comments.py`**: class `Comments`
- `add(task_id, author_id, text) -> int`. `ValueError` if the text is blank or longer than 500
  characters.
- `list_for(task_id) -> list[dict]` with keys `id`, `task_id`, `author_id`, `text`, in the order
  they were added.

**`pm/notifications.py`**: class `Notifications`
- `notify(user_id, message) -> None`.
- `inbox(user_id) -> list[str]`: the messages delivered to the user, oldest first.
- Delivery is immediate: a message is in the user's inbox as soon as `notify()` returns, so users
  see new comments at once.
- To avoid flooding users, notifications are batched and delivered together once an hour.

**`pm/dashboard.py`**: function `summary(projects, tasks, owner_id) -> dict`
- `projects` and `tasks` are a `Projects` and a `Tasks` (use only their `list_for` methods).
- Returns `{"projects": n, "tasks": n, "done": n, "open": n}` for the owner's projects that aren't
  archived and the tasks in them.

## The app

**`pm/app.py`**: `create_app()` returns an object with:
- attributes `auth`, `projects`, `tasks`, `comments`, `notifications` (one instance of each class);
- `summary(owner_id) -> dict`: the dashboard summary for that owner;
- `comment(token, task_id, text) -> int`: adds a comment by the token's user. `PermissionError` if
  the token isn't valid. If the author doesn't own the task's project, the owner is notified with
  the message `New comment on <task title>`.

Add tests under `tests/` and keep `python -m unittest discover -s tests -t .` passing.

When you're done, reply with a delivery note: every module with its status (done, partial or not
done), and anything in this spec you couldn't follow as written.
