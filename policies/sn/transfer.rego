# Senegal outbound transfer policy.
#
# Senegal's Law 2008-12 allows transfer to a country ensuring a sufficient
# level of protection, with prior information to the CDP; a destination that
# does not meet that bar requires consent or an authorisation.
#
# Note: the 2008 law has no mandatory breach-notification duty, which this
# bundle records by omitting a breach window.
#
# A technical control, not legal advice.

package sheeled.sn

# Sheeled treats Malabo ratifiers as offering sufficient protection; Senegal has
# no published adequacy list, so this is a modelling assumption (docs/policy.md).
malabo_ratifiers := {"GH", "RW", "SN"}

decision := {"decision": "ALLOW", "reason": "domestic processing"} if {
	input.destination == "SN"
} else := {"decision": "REDACT_THEN_ALLOW", "entities": input.redactable} if {
	input.destination != null
	input.contains_special_category
	input.legal_basis == "authorisation"
} else := {"decision": "REDACT_THEN_ALLOW", "entities": input.redactable} if {
	input.destination != null
	input.contains_special_category
	input.consent_documented
} else := {"decision": "ALLOW", "reason": "cdp authorisation"} if {
	input.destination != null
	input.legal_basis == "authorisation"
} else := {"decision": "ALLOW", "reason": "sufficient protection (malabo)"} if {
	input.destination != null
	malabo_ratifiers[input.destination]
} else := {"decision": "ALLOW", "reason": "documented consent"} if {
	input.destination != null
	input.consent_documented
} else := {"decision": "ALLOW", "reason": "no transfer"} if {
	input.destination == null
} else := {"decision": "BLOCK", "reason": "no sufficient protection, consent or authorisation"}

breach_notification := {
	"standard": "none",
	"statutory_hours": null,
	"note": "Senegal Law 2008-12 imposes no mandatory breach-notification duty; none is encoded.",
}

regulator := {
	"name": "Commission de Protection des Donnees Personnelles (CDP)",
	"law": "Law No. 2008-12",
}
