# Rwanda outbound transfer policy.
#
# Rwanda's Law 058/2021 restricts transfer of personal data outside Rwanda
# unless the destination ensures an adequate level of protection or the data
# subject consents. Rwanda has ratified the AU Malabo Convention, and Sheeled
# treats fellow Malabo ratifiers as adequate (see docs/policy.md); this is a
# modelling assumption, not an express statutory list.
#
# A technical control, not legal advice.

package sheeled.rw

malabo_ratifiers := {"GH", "RW", "SN"}

decision := {"decision": "ALLOW", "reason": "domestic processing"} if {
	input.destination == "RW"
} else := {"decision": "REDACT_THEN_ALLOW", "entities": input.redactable} if {
	input.destination != null
	input.contains_special_category
	malabo_ratifiers[input.destination]
} else := {"decision": "REDACT_THEN_ALLOW", "entities": input.redactable} if {
	input.destination != null
	input.contains_special_category
	input.consent_documented
} else := {"decision": "ALLOW", "reason": "adequate destination (malabo)"} if {
	input.destination != null
	malabo_ratifiers[input.destination]
} else := {"decision": "ALLOW", "reason": "documented consent"} if {
	input.destination != null
	input.consent_documented
} else := {"decision": "ALLOW", "reason": "no transfer"} if {
	input.destination == null
} else := {"decision": "BLOCK", "reason": "no adequacy or consent for transfer"}

# Rwanda is notable for a 48-hour breach window.
breach_notification := {
	"standard": "within 48 hours",
	"statutory_hours": 48,
	"note": "Law 058/2021 art.43: notify the NCSA within 48 hours of awareness.",
}

regulator := {
	"name": "National Cyber Security Authority (NCSA)",
	"law": "Law No. 058/2021",
}
