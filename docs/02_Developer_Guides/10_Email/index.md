# Email

`framework::control::email` ports `Email` (templated HTML and plain text bodies, the same MIME structure) and
`TransportFactory`, which reads `MAILER_DSN` as in PHP.

## Differences

Only two transports are supported:

- `smtp://host:port`: plain SMTP without TLS or authentication, meant for a local relay or a mail catcher (for
  example `tools/mail-sink.py`)
- `null://null`: discard

The PHP default `sendmail://default` is not executed; the message is only logged. Use a local SMTP relay (for
example Postfix or a relay container) for production mail.

Official counterpart: [Email](https://docs.silverstripe.org/en/6/developer_guides/email/).
