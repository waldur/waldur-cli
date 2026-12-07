# `waldur-cli openstack instance set-metadata`

Set metadata openstack instances (vms).

## Usage

```bash
waldur-cli openstack instance set-metadata <UUID> (--request JSON | --request-file PATH | --generate-skeleton)
```

| Flag | Type | Description |
| --- | --- | --- |
| `<UUID>` | positional | Required unless --generate-skeleton (the template doesn't need a specific resource). |
| `--request JSON` | string | Request body as inline JSON. |
| `--request-file PATH` | path | Read the request body from a JSON or YAML file. |
| `--generate-skeleton [FORMAT]` | json|yaml | Print a fillable template and exit. |

## Examples

```bash
waldur-cli openstack instance set-metadata --generate-skeleton
```

```bash
waldur-cli openstack instance set-metadata <uuid> --request '{"metadata":{}}'
```

## Global options

Every command also accepts `--api-url`, `--token`, `--profile`, `--format`, and `--debug`; mutating commands additionally accept `--dry-run`. See [Getting started](../../1-getting-started.md) for what each does.
