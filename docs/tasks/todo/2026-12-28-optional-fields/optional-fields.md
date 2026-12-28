# Task: Adding Optional Fields to Records

## Motivation

Currently:
- Records have mandatory named fields, where "optionality" is modelled with
  the `Option` type.
- Tuples have optional named fields which default to the default value of
  the type.

Part of the design of this feature was to only allow fields to be skipped in the
context of a constructor, so that we can correctly infer the default value. 

In this task we are going to allow record-variants of an enum to specify that
some fields are optional _and_ allow tuple-variants to an enum to specify
that some fields are mandatory. But this idea does not extend to bare records,
protecting the original design limitation/guarantee.


