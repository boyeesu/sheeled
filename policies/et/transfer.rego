# Ethiopia outbound transfer policy.
#
# Ethiopia's Proclamation 1321/2024, Article 22, is the most restrictive
# regime Sheeled encodes: every controller or processor must store locally
# collected personal data on a server or data centre in Ethiopia, and transfer
# of sensitive data abroad requires prior approval from the Authority.
#
# This bundle therefore blocks all outbound transfers unless the destination is
# Ethiopia itself, or an explicit authority approval is recorded. It is what
# makes a self-hosted guardrail a direct fit for Ethiopian deployments.
#
# A technical control, not legal advice.

package sheeled.et

decision := {"decision": "ALLOW", "reason": "local processing only"} if {
	input.destination == "ET"
} else := {"decision": "REDACT_THEN_ALLOW", "entities": input.redactable} if {
	input.destination != null
	input.legal_basis == "authority_approval"
	input.contains_special_category
} else := {"decision": "ALLOW", "reason": "authority approval"} if {
	input.destination != null
	input.legal_basis == "authority_approval"
} else := {"decision": "ALLOW", "reason": "no transfer"} if {
	input.destination == null
} else := {"decision": "BLOCK", "reason": "Ethiopia mandates localisation; cross-border transfer needs Authority approval"}

breach_notification := {
	"standard": "within 72 hours",
	"statutory_hours": 72,
	"note": "Proclamation 1321/2024 arts.43-44: notify the ECA within 72 hours, and the data subject within 72 hours.",
}

regulator := {
	"name": "Ethiopian Communications Authority (ECA)",
	"law": "Personal Data Protection Proclamation No. 1321/2024",
}
