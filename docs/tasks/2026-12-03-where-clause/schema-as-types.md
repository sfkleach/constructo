Here is a schema for fictional account information:
```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "title": "Account",
  "type": "object",
  "properties": {
    "username": {
      "type": "string",
      "minLength": 3,
      "maxLength": 20,
      "pattern": "^[a-z][a-z0-9_]*$",
      "not": { "enum": ["admin", "root", "system"] }
    },
    "password": {
      "type": "string",
      "minLength": 12,
      "allOf": [
        { "pattern": "[A-Z]" },
        { "pattern": "[a-z]" },
        { "pattern": "[0-9]" }
      ]
    },
    "branch": {
      "type": "string",
      "anyOf": [
        { "const": "main" },
        { "pattern": "^(feature|fix)/.+$" }
      ]
    }
  },
  "required": ["username", "password"]
}
```

Here's the equivalent Constructo:
```
enum Account = Account{ username: String, password: String, branch: Option<String> }
    where username =~ full ⫽[a-z][a-z0-9_]*⫽
    and username.char_count() in 3..=20
    and not(username in ["admin", "root", "system"])
    and password.char_count() >= 12
    and password =~ substring ⫽[A-Z]⫽
    and password =~ substring ⫽[a-z]⫽
    and password =~ substring ⫽[0-9]⫽
    and match branch {
        Some(b) => b =~ full ⫽main|(feature|fix)/.+⫽,
        None => true
    };
```

`char_count()` counts code points, as JSON Schema's `minLength` and `maxLength` do. Strings have no `len()`, since
it is ambiguous between characters and bytes; see decision 23 in [where-clause.md](where-clause.md).
