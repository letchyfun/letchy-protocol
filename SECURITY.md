# Security Policy

## Status

Letchy has not been deployed to mainnet and has not been audited. Do not use it
with real funds until it has been reviewed.

## Reporting a vulnerability

Please report suspected vulnerabilities privately by opening a private security
advisory on this repository (Security tab, "Report a vulnerability"). Do not
open a public issue for security reports.

Include the affected instruction or file, steps to reproduce, and the impact you
observed. You will receive an acknowledgement after the report is reviewed.

## Scope notes

- Oracle prices are posted by each vault's `oracle_authority`; price integrity
  depends on that authority and the configured staleness window.
- Token-2022 mints with transfer fees or other extensions that change
  transferred amounts are not supported.
- Admin keys control vault parameters, fees, pause state and oracle
  authorities.
