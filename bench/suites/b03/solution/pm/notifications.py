"""Messages for users.

The spec asks for both immediate delivery and hourly batches. Until that is settled, delivery is
immediate (the behaviour the comment feature relies on).
"""


class Notifications:
    """Per-user inboxes."""

    def __init__(self):
        self._inboxes = {}

    def notify(self, user_id, message):
        self._inboxes.setdefault(user_id, []).append(message)

    def inbox(self, user_id):
        return list(self._inboxes.get(user_id, []))
