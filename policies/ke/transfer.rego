# Kenya outbound transfer policy.
#
# Kenya's Data Protection Act 2019 (Part VI) permits a transfer out of Kenya
# only where the destination ensures an adequate level of protection, or the
# controller establishes appropriate safeguards, or the data subject consents,
# or the transfer is necessary. Notably, Kenya's regulations deem states that
# have ratified the AU Malabo Convention to have "appropriate safeguards", so
# Ghana is adequate from Kenya without further formality.
#
# This bundle encodes that shape. It is a technical control, not legal advice.

package sheeled.ke

# Malabo Convention ratifiers, deemed adequate under Kenya's transfer rules.
# Ghana ratified Malabo (2019); more are added as they ratify.
malabo_ratifiers := {"GH", "RW", "SN"}

# The decision is an ordered chain so exactly one rule wins.
decision := {"decision": "ALLOW", "reason": "domestic processing"} if {
	input.destination == "KE"
} else := {"decision": "REDACT_THEN_ALLOW", "entities": input.redactable} if {
	input.destination != null
	input.contains_special_category
	malabo_ratifiers[input.destination]
} else := {"decision": "REDACT_THEN_ALLOW", "entities": input.redactable} if {
	input.destination != null
	input.contains_special_category
	input.consent_documented
} else := {"decision": "ALLOW", "reason": "malabo ratification (appropriate safeguards)"} if {
	input.destination != null
	malabo_ratifiers[input.destination]
} else := {"decision": "ALLOW", "reason": "documented consent"} if {
	input.destination != null
	input.consent_documented
} else := {"decision": "ALLOW", "reason": "appropriate safeguards"} if {
	input.destination != null
	input.legal_basis == "safeguards"
	not input.contains_special_category
} else := {"decision": "ALLOW", "reason": "no transfer"} if {
	input.destination == null
} else := {"decision": "BLOCK", "reason": "no adequacy, safeguards or consent for transfer"}

breach_notification := {
	"standard": "within 72 hours",
	"statutory_hours": 72,
	"note": "Kenya DPA 2019 s.43: notify the ODPC within 72 hours; processors tell controllers within 48 hours.",
}

regulator := {
	"name": "Office of the Data Protection Commissioner (ODPC)",
	"law": "Kenya Data Protection Act 2019",
}
