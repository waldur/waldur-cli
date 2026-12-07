# `waldur-cli openstack subnet update`

Update openstack subnets.

## Usage

```bash
waldur-cli openstack subnet update <UUID> (--request JSON | --request-file PATH | --generate-skeleton)
```

| Flag | Type | Description |
| --- | --- | --- |
| `<UUID>` | positional | Required unless --generate-skeleton (the template doesn't need a specific resource). |
| `--request JSON` | string | Request body as inline JSON. |
| `--request-file PATH` | path | Read the request body from a JSON or YAML file. |
| `--generate-skeleton [FORMAT]` | json|yaml | Print a fillable template and exit, instead of sending a request. |

## Examples

See the fillable template first:

```bash
waldur-cli openstack subnet update --generate-skeleton
```

Then fill it in and submit (only the fields you're changing need a value -- `null` fields in the template are omitted, not sent literally):

```bash
waldur-cli openstack subnet update <uuid> --request '{"allocation_pools":null,"cidr":null,"description":null,"disable_gateway":null,"dns_nameservers":null,"gateway_ip":null,"host_routes":null,"ipv6_address_mode":null,"ipv6_ra_mode":null,"name":"","router":null,"skip_router_connection":null}'
```

## Global options

Every command also accepts `--api-url`, `--token`, `--profile`, `--format`, and `--debug`; mutating commands additionally accept `--dry-run`. See [Getting started](../../1-getting-started.md) for what each does.
