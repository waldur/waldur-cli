# `waldur-cli openstack port create`

Create openstack ports.

## Usage

```bash
waldur-cli openstack port create (--request JSON | --request-file PATH | --generate-skeleton)
```

| Flag | Type | Description |
| --- | --- | --- |
| `--request JSON` | string | Request body as inline JSON. |
| `--request-file PATH` | path | Read the request body from a JSON or YAML file. |
| `--generate-skeleton [FORMAT]` | json|yaml | Print a fillable template and exit, instead of sending a request. |

## Examples

See the fillable template first:

```bash
waldur-cli openstack port create --generate-skeleton
```

Then fill it in and submit:

```bash
waldur-cli openstack port create --request '{"description":null,"fixed_ips":null,"mac_address":null,"name":"","network":null,"port_security_enabled":null,"security_groups":null,"target_tenant":null}'
```

## Global options

Every command also accepts `--api-url`, `--token`, `--profile`, `--format`, and `--debug`; mutating commands additionally accept `--dry-run`. See [Getting started](../../1-getting-started.md) for what each does.
