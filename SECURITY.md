# Security

Windows Flow runs on people's desktops and updates itself, so please report weaknesses **privately**: on the repository's
*Security* tab choose *Report a vulnerability*. Say what someone could do, how, and in which version (`About Windows Flow`).

You will get an answer within a week. Once a fix is out, the problem is described openly, with thanks to you if you like.

Only the newest version gets fixes; copies from the releases page fetch it by themselves.

## What to know

- Updates come only from this repository's GitHub releases, over HTTPS, and are used only if their SHA-256 matches the
  one GitHub gives. That protects against a broken or altered download. It does **not** protect against someone who
  controls the repository, and the program is not signed yet.
- Windows Flow never asks for administrator rights. A program that does and calls itself Windows Flow is not ours.
