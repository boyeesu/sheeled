# Tanzania outbound transfer policy.
#
# Tanzania's PDPA 2022 requires a permit from the PDPC for any cross-border
# transfer. There is no adequacy mechanism and no standard contractual clauses,
# so the permit is the only route, which this bundle reflects by allowing a
# transfer only on a recorded permit.
#
# A technical control, not legal advice.

package sheeled.tz

decision := {"decision": "ALLOW", "reason": "domestic processing"} if {
	input.destination == "TZ"
} else := {"decision": "REDACT_THEN_ALLOW", "entities": input.redactable} if {
	input.destination != null
	input.legal_basis == "permit"
	input.contains_special_category
} else := {"decision": "ALLOW", "reason": "pdpc permit"} if {
	input.destination != null
	input.legal_basis == "permit"
} else := {"decision": "ALLOW", "reason": "no transfer"} if {
	input.destination == null
} else := {"decision": "BLOCK", "reason": "Tanzania requires a PDPC permit for any cross-border transfer"}

# PDPA 2022 s.27(5) requires notification "without any undue delay" and sets no
# number of hours. 72h is a working convention borrowed from neighbouring
# regimes, not a statutory clock, so it is recorded as guidance only.
breach_notification := {
	"standard": "without undue delay",
	"statutory_hours": null,
	"guidance_hours": 72,
	"note": "Tanzania PDPA 2022 s.27(5): no fixed hours; 72h is a working target.",
}

regulator := {
	"name": "Personal Data Protection Commission (PDPC)",
	"law": "Personal Data Protection Act 2022 (Cap. 44)",
}
