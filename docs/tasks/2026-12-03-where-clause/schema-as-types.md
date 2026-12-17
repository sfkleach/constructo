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

Here's the equivalence Constructo:
```
enum Account = Account{ username: String, password: String, branch: Option<String> }
    where username =~ ⫽[a-z][a-z0-9_]⫽
    and username.len() in range(3, 21)
    and username not in ["admin", "root", "system"]
    and password.len() >= 12
    and password =~ substring ⫽[A-Z]⫽
    and password =~ substring ⫽[a-z]⫽
    and password =~ substring ⫽[0-9]⫽
    and match branch {
        Some(b) => b =~ ⫽main|(feature|fix)/.+⫽
        None => true
    }
```
