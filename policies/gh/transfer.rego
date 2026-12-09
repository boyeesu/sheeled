# Ghana outbound transfer policy.
#
# Ghana's Data Protection Act 2012 (Act 843) restricts the transfer of personal
# data out of Ghana unless the destination ensures an adequate level of
# protection or the data subject consents. Ghana has ratified the AU Malabo
# Convention (2019).
#
# This bundle encodes that shape. It is a technical control, not legal advice.

package sheeled.gh

# Sheeled treats Malabo ratifiers as offering adequate protection; Ghana has
# no published adequacy list, so this is a modelling assumption (docs/policy.md).
malabo_ratifiers := {"GH", "RW", "SN"}

decision := {"decision": "ALLOW", "reason": "domestic processing"} if {
	input.destination == "GH"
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

# Act 843 s.31 sets no fixed number of hours: notification must be made "as soon
# as reasonably practicable" after discovery. The Data Protection Commission's
# own guidance asks for reporting within 72 hours where feasible, so 72 is
# recorded as regulator guidance, not as the statutory clock.
breach_notification := {
	"standard": "as soon as reasonably practicable",
	"statutory_hours": null,
	"guidance_hours": 72,
	"note": "Ghana Act 843 s.31: no statutory hours; DPC guidance expects 72h where feasible.",
}

regulator := {
	"name": "Data Protection Commission (Ghana)",
	"law": "Data Protection Act 2012 (Act 843)",
}
