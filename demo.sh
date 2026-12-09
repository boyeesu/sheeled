#!/usr/bin/env bash
# Sheeled demo. Run from the repository root:  ./demo.sh
#
# Every command below is real and the output is what Sheeled actually prints.

set -euo pipefail

CLI="cargo run -q -p sheeled-cli --"

hr() { printf '\n\033[1m%s\033[0m\n' "$1"; }

hr "1. Detect African PII (Nigeria)"
$CLI scan "Customer NIN 13478900989, BVN 22134567890, account 0123456785, phone +2348021234567."

hr "2. A bare digit string with no context is suppressed"
# The same 11-digit value with no NIN/BVN keyword nearby is ignored.
$CLI scan "Order reference 13478900989 was shipped to the Lagos office."

hr "3. A checksum decides: this looks like a NUBAN, and validates"
$CLI scan "Please transfer to account 0123456785 today."

hr "4. Cross-country scan: each identifier is attributed to its own country"
$CLI scan "SA ID 9807055009087, Kenya phone +254712123456, Ghana Card GHA-123456789-1, Egypt ID 28204270337846"

hr "5. Redaction (reversible tokens available; mask is the default)"
$CLI scan --json "NIN 13478900989" | head -20
$CLI redact "Pay to NIN 13478900989 account 0123456785"

hr "6. Cross-border transfer enforcement (Rego policy, offline)"
printf '  %-8s %-8s %s\n' "FROM" "TO" "DECISION"
for pair in NG:KE NG:GH KE:GH KE:ZA ZA:NG GH:NG EG:GH; do
  from="${pair%%:*}"; to="${pair##*:}"
  decision=$($CLI check --from "$from" --to "$to" 2>/dev/null \
    | grep '"decision"' | sed 's/.*: *"//; s/".*//')
  printf '  %-8s %-8s %s\n' "$from" "$to" "$decision"
done

hr "7. Registered country packs"
$CLI packs

hr "7b. Every jurisdiction's transfer regime differs"
printf '  %-4s %-4s %-16s %s\n' "FROM" "TO" "BASIS" "DECISION"
for pair in ET:KE:- ET:ET:- TZ:KE:- TZ:KE:permit MA:NG:- MA:NG:authorisation NG:GH:- NG:GH:consent ; do
  IFS=: read from to basis <<< "$pair"
  args=""; [ "$basis" = "authorisation" ] && args="--basis authorisation"
  [ "$basis" = "permit" ] && args="--basis permit"
  [ "$basis" = "consent" ] && args="--consent"
  decision=$($CLI check --from "$from" --to "$to" $args 2>/dev/null | grep '"decision"' | sed 's/.*: *"//; s/".*//')
  printf '  %-4s %-4s %-16s %s\n' "$from" "$to" "${basis:--}" "$decision"
done

hr "8. Content safety: fraud patterns in African languages"
$CLI content "Boss, kindly send your pin so we can reverse the failed transfer."
$CLI content "Tuma namba yako ya siri haraka, akaunti yako itafungwa."

hr "9. Audit trail (hash-chained, Ed25519-signed, no raw PII)"
printf '  Start the server with:  cargo run -p sheeled-server -- --bind 127.0.0.1:8081 --origin NG\n'
printf '  Then:  curl -s localhost:8081/audit        # signed records\n'
printf '         curl -s localhost:8081/audit/pubkey # verify offline\n'
printf '  An exported record stores entity kinds and spans, never the matched value.\n'

hr "Done."
printf 'To run the guardrail service:  cargo run -p sheeled-server -- --bind 127.0.0.1:8081 --origin NG\n'
printf 'For Envoy, add:                --ext-proc-bind 0.0.0.0:8083\n'
