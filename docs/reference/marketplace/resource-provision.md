# `waldur-cli marketplace resource provision`

Provision marketplace resources (provision/terminate any offering) via a marketplace order.

## Usage

```bash
waldur-cli marketplace resource provision (--request JSON | --request-file PATH | --generate-skeleton)
```

| Flag | Type | Description |
| --- | --- | --- |
| `--request JSON` | string | The order body as inline JSON. |
| `--request-file PATH` | path | Read the order body from a JSON or YAML file. |
| `--generate-skeleton [FORMAT]` | json|yaml | Print a fillable order template and exit. |
| `--no-wait` | flag | Submit and return immediately, without polling the order to completion. |
| `--timeout N` | integer | Seconds to wait for the order to complete before giving up (default 600). |
| `--interval N` | integer | Seconds between polls (default 3). |

## Examples

See the fillable template first:

```bash
waldur-cli marketplace resource provision --generate-skeleton
```

Then fill it in and submit:

```bash
waldur-cli marketplace resource provision --request '{"accepting_terms_of_service":true,"attributes":{"description":null,"name":null},"callback_url":null,"limits":null,"offering":"","plan":null,"project":"","request_comment":null,"slug":null,"spending_limits":null,"start_date":null}'
```

Fire-and-forget, checking on it later from the printed order UUID:

```bash
waldur-cli marketplace resource provision --request-file order.yaml --no-wait --format json
```

## Global options

Every command also accepts `--api-url`, `--token`, `--profile`, `--format`, and `--debug`; mutating commands additionally accept `--dry-run`. See [Getting started](../../1-getting-started.md) for what each does.
