# `waldur-cli openstack tenant create-floating-ip`

Create floating ip openstack tenants.

## Usage

```bash
waldur-cli openstack tenant create-floating-ip <UUID> (--request JSON | --request-file PATH | --generate-skeleton)
```

| Flag | Type | Description |
| --- | --- | --- |
| `<UUID>` | positional | Required unless --generate-skeleton (the template doesn't need a specific resource). |
| `--request JSON` | string | Request body as inline JSON. |
| `--request-file PATH` | path | Read the request body from a JSON or YAML file. |
| `--generate-skeleton [FORMAT]` | json|yaml | Print a fillable template and exit. |

## Examples

```bash
waldur-cli openstack tenant create-floating-ip --generate-skeleton
```

```bash
waldur-cli openstack tenant create-floating-ip <uuid> --request '{"dns_domain":null,"dns_name":null,"router":null}'
```

## Global options

Every command also accepts `--api-url`, `--token`, `--profile`, `--format`, and `--debug`; mutating commands additionally accept `--dry-run`. See [Getting started](../../1-getting-started.md) for what each does.
