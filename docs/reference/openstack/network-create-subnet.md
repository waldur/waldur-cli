# `waldur-cli openstack network create-subnet`

Create subnet openstack networks.

## Usage

```bash
waldur-cli openstack network create-subnet <UUID> (--request JSON | --request-file PATH | --generate-skeleton)
```

| Flag | Type | Description |
| --- | --- | --- |
| `<UUID>` | positional | Required unless --generate-skeleton (the template doesn't need a specific resource). |
| `--request JSON` | string | Request body as inline JSON. |
| `--request-file PATH` | path | Read the request body from a JSON or YAML file. |
| `--generate-skeleton [FORMAT]` | json|yaml | Print a fillable template and exit. |

## Examples

```bash
waldur-cli openstack network create-subnet --generate-skeleton
```

```bash
waldur-cli openstack network create-subnet <uuid> --request '{"allocation_pools":null,"cidr":null,"description":null,"disable_gateway":null,"dns_nameservers":null,"gateway_ip":null,"host_routes":null,"ipv6_address_mode":null,"ipv6_ra_mode":null,"name":"","router":null,"skip_router_connection":null}'
```

## Global options

Every command also accepts `--api-url`, `--token`, `--profile`, `--format`, and `--debug`; mutating commands additionally accept `--dry-run`. See [Getting started](../../1-getting-started.md) for what each does.
