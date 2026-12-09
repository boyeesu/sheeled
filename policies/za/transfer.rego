# South Africa outbound transfer policy.
#
# POPIA s.72 permits a transfer of personal information out of South Africa
# only where the recipient is subject to a law, binding corporate rules or a
# binding agreement that provides an adequate level of protection
# substantially similar to POPIA, or the data subject consents, or the
# transfer is necessary for a contract or other enumerated reason.
#
# This bundle encodes that shape. It is a technical control, not legal advice.

package sheeled.za

decision := {"decision": "ALLOW", "reason": "domestic processing"} if {
	input.destination == "ZA"
} else := {"decision": "REDACT_THEN_ALLOW", "entities": input.redactable} if {
	input.destination != null
	input.contains_special_category
	input.legal_basis == "comparable_protection"
} else := {"decision": "REDACT_THEN_ALLOW", "entities": input.redactable} if {
	input.destination != null
	input.contains_special_category
	input.consent_documented
} else := {"decision": "ALLOW", "reason": "comparable protection"} if {
	input.destination != null
	input.legal_basis == "comparable_protection"
} else := {"decision": "ALLOW", "reason": "documented consent"} if {
	input.destination != null
	input.consent_documented
} else := {"decision": "ALLOW", "reason": "no transfer"} if {
	input.destination == null
} else := {"decision": "BLOCK", "reason": "no comparable protection or consent for transfer"}

# POPIA s.22 sets no fixed number of hours: the responsible party must notify
# the Regulator and the data subject "as soon as reasonably possible" after
# discovery. The 72-hour figure is the GDPR's and has no statutory force here,
# so no numeric breach window is encoded.
breach_notification := {
	"standard": "as soon as reasonably possible",
	"statutory_hours": null,
	"note": "POPIA s.22: no fixed hours; 72h is a common internal target only.",
}

regulator := {
	"name": "The Information Regulator (South Africa)",
	"law": "Protection of Personal Information Act 2013 (POPIA)",
}
