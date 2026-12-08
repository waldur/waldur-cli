# `waldur-cli openstack security-group get`

Get openstack security groups.

## Usage

```bash
waldur-cli openstack security-group get <UUID> [OPTIONS]
```

| Flag | Type | Description |
| --- | --- | --- |
| `<UUID>` | positional, required | uuid of the resource. |
| `--jmespath EXPR` | string | Reshape the fetched object client-side (https://jmespath.org), e.g. `name` (printed bare) or `{name: name, uuid: uuid}`. |
| `--format FORMAT` | string | table, json, tsv, toon, or ndjson. |

## Examples

```bash
waldur-cli openstack security-group get <uuid> --format json
```

Pick just the fields you need, client-side:

```bash
waldur-cli openstack security-group get <uuid> --jmespath '{uuid: uuid, name: name}' --format json
```

## Global options

Every command also accepts `--api-url`, `--token`, `--profile`, `--format`, and `--debug`; mutating commands additionally accept `--dry-run`. See [Getting started](../../1-getting-started.md) for what each does.
