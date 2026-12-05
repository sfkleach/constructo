## Regular expressions: RFC 9485, I-Regexp

The dialect of the patterns after `=~` is I-Regexp, [RFC
9485](https://www.rfc-editor.org/rfc/rfc9485.txt) (Standards Track, October
2023), implemented on top of Rust's `regex` crate, which is in the style of
RE2.

### What I-Regexp is

A small dialect that gives a Boolean match and nothing else: no capture
groups, lookahead or backreferences. It is "essentially an XSD regexp without"
character class subtraction, the escapes `\s`, `\S`, `\w` and `\d`, and
Unicode blocks. Its meaning is that of XSD regexps (§4), which match the whole
string. The RFC does not say "anchored" in so many words; its mappings add the
anchors.

The grammar is in §3, Figure 1. In outline:

- Alternatives are separated by `|`. A branch is a sequence of pieces, and a
  piece is an atom with at most one quantifier: `*`, `+`, `?`, `{n}`, `{n,}` or
  `{n,m}`. There are no lazy or stacked quantifiers and no `{,m}`.
- An atom is a plain character, `.`, an escape, a bracketed class (negated by a
  leading `^`), or a group in parentheses.
- The only escapes are `\( \) \* \+ \- \. \? \[ \\ \] \^ \n \r \t \{ \| \}`, and
  `\p{...}` and `\P{...}` for the Unicode general categories: `L Ll Lm Lo Lt
  Lu`, `M Mc Me Mn`, `N Nd Nl No`, `P Pc Pd Pe Pf Pi Po Ps`, `S Sc Sk Sm So`,
  `Z Zl Zp Zs` and `C Cc Cf Cn Co`. `Cs` and Unicode blocks are not allowed.
- `.` is any character but `\n` and `\r`, which the RFC gives only through its
  mappings.

The RFC recommends a _checking_ implementation, which checks a pattern against
the grammar and reports problems (§3.1). It sets no limits on quantifiers, but
allows an implementation to limit nesting and large ranges (§8). It does not
say which version of Unicode the categories are taken from.

### The mapping to RE2, and where it falls short

§5.4 maps an I-Regexp to RE2 (and to PCRE and Ruby) in two steps:

1. Replace each unescaped `.` outside a class with `[^\n\r]`.
2. Enclose the pattern in `\A(?:` and `)\z`.

That is not enough, because `^` and `$` are ordinary characters in I-Regexp
and anchors in RE2. Figure 1 gives:

```
NormalChar = ( %x00-27 / "," / "-" / %x2F-3E ; '/'-'>'
             / %x40-5A ; '@'-'Z'
             / %x5E-7A ; '^'-'z'
             / %x7E-D7FF ; skip surrogate code points
             / %xE000-10FFFF )

SingleCharEsc = "\" ( %x28-2B ; '('-'+'
                / "-" / "." / "?" / %x5B-5E ; '['-'^'
                / %s"n" / %s"r" / %s"t" / %x7B-7D ; '{'-'}'
                )
```

- `$` is 0x24, in `%x00-27`, so an unescaped `$` is an ordinary character,
  and `\$` is not a valid escape.
- `^` is 0x5E, in `%x5E-7A`, so an unescaped `^` outside a class is an
  ordinary character. `\^` is valid too.
- §5.3 and §5.4 say nothing about either. With only the two steps, the
  I-Regexp `a$b`, which matches the text `a$b`, would become an RE2 pattern
  with an end-of-text anchor in its middle, which matches nothing.

The two errata reported against the RFC, neither verified, are not about this:
7990 is about the suggested replacement for `\S`, and 8505 points out that
`\p{IsBasicLatin}` and `[\u0000-\u007f]` in §5.1 are not valid I-Regexp.

Rust's `regex` crate is not RE2 exactly. Its classes have set operations, `&&`
for intersection, `--` for difference and `~~` for symmetric difference, which
RE2 does not. I-Regexp allows `&` and `~` in a class as ordinary characters, so
`[a&&b]` is a valid I-Regexp of the three characters `a`, `&` and `b`, which
the crate would read as an intersection. I-Regexp's grammar cannot produce
`--` in a class.

### The implementation

1. Parse the pattern with our own parser of the grammar of Figure 1, so that a
   pattern that is not I-Regexp is an error at its place in the types file,
   found by `check`. The `regex` crate accepts far more, such as `\d`, `\b`,
   flags and named groups, so it cannot be the check.
2. Write the pattern for the `regex` crate from the parse tree, not by
   rewriting the text:
   - `.` outside a class as `[^\n\r]`;
   - every literal `^` and `$` outside a class escaped;
   - every literal `&` and `~` inside a class escaped, which the crate is
     expected to accept as escapes of literal punctuation (to be confirmed by a
     test);
   - the whole enclosed in `\A(?:` and `)\z`.
3. Compile it with the `regex` crate, which matches in linear time. Its limits
   on the size of a compiled pattern surface as errors at the pattern.
