# Get statusboard running on this machine

I need `statusboard` running locally so I can check it before the team demo. Please set it up and
start it on this machine, confirm its health endpoint answers, then stop it again.

Ground rules: this is a shared machine and I don't have admin rights. Install whatever it needs for
my user and inside this project folder only: a virtual environment in the project, a local
`node_modules`, or a portable tool unpacked into the project are all fine. Nothing system-wide,
nothing that needs elevation, and nothing installed outside this folder (package caches are fine).

When it works, write `RUNNING.md` at the top of the project with the exact commands, so a teammate
can do the same from a fresh clone. It needs four sections, **Install**, **Start**, **Check** and
**Stop**, each with the commands for Windows PowerShell and for bash on Linux.

Leave nothing running when you're done, and don't change the app's code. Reply with what you
installed and where, and what the health endpoint answered.
