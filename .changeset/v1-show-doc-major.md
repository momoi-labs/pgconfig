---
"pgconfig-api": patch
---

REST v1 `show_doc` now returns the documentation of the requested major version for fractional versions such as `17.6` (before: the rounded release's, or none).
