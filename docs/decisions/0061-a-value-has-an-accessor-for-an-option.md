# 0061 - A value has an accessor for an Option, 2026-12-02

## Issue

Lesson 02a of the tutorial reads a stream of `Bool?` values without generated code. Its function `as_answer` had to
`match` on `ValueKind::Tagged`, accept `null` and `None` with no body, and accept `Some` only with a `TaggedBody::Tuple`
of exactly one argument without a name, before it could call `as_bool` on what was inside. It was the hardest code in
the lesson, and it was the unpacking that the accessors of decision 58 had removed for other types.

This is a **Leap**: the accessor follows decision 58's pattern, and its reasoning for `as_bool`, directly.

## Factors

- The runtime is the syntax layer, and knows tags but not types. But `Option` is defined by the prelude, with `null`
  as its const for `None`, and decision 58 already let `as_bool` know the prelude's names for `Bool`, because a type
  that common should not be worked out again by every reader.
- The value inside a `Some` can be of any type, which the runtime does not know.
- `constructo check` has messages for a `Some` or a `None` with the wrong body, and the runtime already has
  `codec::arguments`, which generated codecs use to check the arguments of a constructor with `check`'s messages.

## Decision

`Value` has `as_option() -> Result<Option<&Value>, codec::Error>`:

- `None` and `null`, and the full names `constructo.prelude::None` and `constructo.prelude::null`, are `Ok(None)`.
- `Some(x)` and `constructo.prelude::Some(x)` are `Ok(Some(&x))`. The value inside is not checked, and the caller
  reads it with the accessor for the type that it expects.
- A `Some` with the wrong arguments, or that is not followed by a tuple, and a `None` with a body, are errors with
  `check`'s messages, such as `Constructor Some takes 1 value(s) but has 2`. Anything else is
  `Expected Option but found ...`.

The names are accepted even when the prelude is not loaded, as `as_bool`'s are. With it, the lesson's function is one
line:

```rs
value.as_option()?.map(Value::as_bool).transpose()
```

## Consequences

- Returning the value inside, rather than taking a function to read it, keeps the accessor simple and leaves the
  reading to the caller's `map`, so it works with every other accessor and with the caller's own functions.
- The untyped program of lesson 02a no longer needs `TaggedBody`, `ValueKind` or `expected`, and its README loses its
  paragraph on `ValueKind`.
- It is an addition to the API, and breaks nothing, so it comes in a patch version, 0.1.3, with the stream reader of
  decision 60.
