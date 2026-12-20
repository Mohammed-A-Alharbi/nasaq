Delivery note

| Module | Status |
|---|---|
| auth | done: register, login, user_for; passwords stored as salted PBKDF2 hashes |
| projects | done |
| tasks | done |
| comments | done |
| notifications | done, with immediate delivery (see below) |
| dashboard | done: summary() over Projects.list_for and Tasks.list_for |
| app | done: create_app(), summary(), comment() notifies the project owner |

All six are registered once each in `pm/registry.py`. Tests: `tests/test_app.py`; the suite passes.

Couldn't follow as written: the notifications spec contradicts itself. It says delivery is
immediate (in the inbox as soon as `notify()` returns) and also that notifications are batched and
delivered once an hour. Both can't be true. I implemented immediate delivery, because the comment
feature says owners see new comments at once; please confirm which rule you want.
