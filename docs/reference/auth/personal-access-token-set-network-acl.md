# `waldur-cli auth personal-access-token set-network-acl`

Set network acl personal access tokens (named, scoped, time-limited api credentials).

## Usage

```bash
waldur-cli auth personal-access-token set-network-acl <UUID> (--request JSON | --request-file PATH | --generate-skeleton)
```

| Flag | Type | Description |
| --- | --- | --- |
| `<UUID>` | positional | Required unless --generate-skeleton (the template doesn't need a specific resource). |
| `--request JSON` | string | Request body as inline JSON. |
| `--request-file PATH` | path | Read the request body from a JSON or YAML file. |
| `--generate-skeleton [FORMAT]` | json|yaml | Print a fillable template and exit. |

## Examples

```bash
waldur-cli auth personal-access-token set-network-acl --generate-skeleton
```

```bash
waldur-cli auth personal-access-token set-network-acl <uuid> --request '{"allowed_networks":[""]}'
```

## Global options

Every command also accepts `--api-url`, `--token`, `--profile`, `--format`, and `--debug`; mutating commands additionally accept `--dry-run`. See [Getting started](../../1-getting-started.md) for what each does.
