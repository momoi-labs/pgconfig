---
name: "composite_type_mismatch"
version: "19"
type: "enum"
category: "Developer Options"
short_desc: "Sets how version mismatches of composite values are handled."
extra_desc: "Reading a composite value whose row type was altered incompatibly after the value was created normally causes PostgreSQL to report an error. This parameter controls that behavior. Anything other than \"error\", i.e. \"warn\" or \"disabled\", is not safe."
context: "superuser"
default: "error"
values: ["error", "warn", "disabled"]
url: "https://www.postgresql.org/docs/19/runtime-config-developer.html#GUC-COMPOSITE-TYPE-MISMATCH"
---

Reading a composite value whose row type was altered in an incompatible way after the value was created normally causes PostgreSQL to report an error. This parameter controls that behavior. With the default, `error`, an error is reported, aborting the current transaction. With `warn`, the system warns about mismatches but allows execution to continue. With `disabled`, the check is not performed at all.

Settings other than `error` may *cause crashes, wrong results, or other serious problems*. Only superusers and users with the appropriate `SET` privilege can change this setting.
