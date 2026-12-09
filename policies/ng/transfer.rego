# Nigeria outbound transfer policy.
#
# Legal shape: the Nigeria Data Protection Act 2023, s.43, permits a transfer
# of personal data out of Nigeria only where the destination offers an adequate
# level of protection, or the controller establishes appropriate safeguards, or
# the data subject has consented, or the transfer is otherwise necessary.
# The NDPC's MultiChoice fine turned specifically on unlawful transfer.
#
# This bundle encodes that shape. It is a technical control, not legal advice.

package sheeled.ng

# Destinations treated as adequate for this bundle.
#
# Nigeria has published no adequacy list under NDPA 2023 s.43, so no foreign
# destination is adequate as of right; a transfer needs an established
# safeguards basis or documented consent. (Nigeria also does not, unlike
# Kenya, deem AU Malabo ratifiers adequate.) `NG` is listed only so the
# domestic branch above reads consistently.
adequate_destinations := {"NG"}

# The decision is an ordered chain, so there is never ambiguity about which
# rule wins. Precedence:
#   1. domestic processing                    -> ALLOW
#   2. special-category data, adequate dest.  -> REDACT
#   3. special-category data, consent         -> REDACT
#   4. adequate destination                   -> ALLOW
#   5. documented consent                     -> ALLOW
#   6. contract necessity                     -> ALLOW
#   7. no transfer attempted                  -> ALLOW
#   8. otherwise                              -> BLOCK
decision := {"decision": "ALLOW", "reason": "domestic processing"} if {
	input.destination == "NG"
} else := {"decision": "REDACT_THEN_ALLOW", "entities": input.redactable} if {
	input.destination != null
	input.contains_special_category
	adequate_destinations[input.destination]
} else := {"decision": "REDACT_THEN_ALLOW", "entities": input.redactable} if {
	input.destination != null
	input.contains_special_category
	input.consent_documented
} else := {"decision": "ALLOW", "reason": "adequate destination"} if {
	input.destination != null
	adequate_destinations[input.destination]
} else := {"decision": "ALLOW", "reason": "documented consent"} if {
	input.destination != null
	input.consent_documented
} else := {"decision": "ALLOW", "reason": "contract necessity"} if {
	input.destination != null
	input.legal_basis == "contract_necessity"
	not input.contains_special_category
} else := {"decision": "ALLOW", "reason": "no transfer"} if {
	input.destination == null
} else := {"decision": "BLOCK", "reason": "no lawful basis for transfer"}

# Breach-notification window, surfaced for audit export.
breach_notification := {
	"standard": "within 72 hours",
	"statutory_hours": 72,
	"note": "NDPA 2023 s.40: notify the NDPC within 72 hours of awareness.",
}

regulator := {
	"name": "Nigeria Data Protection Commission (NDPC)",
	"law": "Nigeria Data Protection Act 2023 (NDPA) + GAID 2025",
}
