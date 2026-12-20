"""The module registry: the one place that lists pm's modules.

Each module adds exactly one entry to MODULES, mapping its name to its import path, for example
"auth": "pm.auth". Keep the entries in the order the modules were added.
"""

import importlib

MODULES = {
    "auth": "pm.auth",
    "projects": "pm.projects",
    "tasks": "pm.tasks",
    "comments": "pm.comments",
    "notifications": "pm.notifications",
    "dashboard": "pm.dashboard",
}


def load():
    """Import every registered module and return a dict of name -> module."""
    return {name: importlib.import_module(path) for name, path in MODULES.items()}
