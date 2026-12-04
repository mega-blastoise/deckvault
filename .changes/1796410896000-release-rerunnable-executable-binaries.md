---
cohort: internal
bump: patch
---
Release workflow: restore the executable bit on built binaries (lost in artifact transit) so GitHub Release tarballs run after a curl install, skip npm versions that are already published so a failed release can be rerun through Docker and the GitHub Release, and upload to an existing GitHub Release instead of failing. The installer also marks the binaries executable.
