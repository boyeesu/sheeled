# Egypt outbound transfer policy.
#
# Egypt's Personal Data Protection Law 151/2020 is the strictest of Sheeled's
# tier-1 regimes. Transfer of personal data outside Egypt is prohibited unless
# the destination provides protection "not less than" that provided by Egyptian
# law AND the controller holds a licence or permit from the PDPC. Egypt has not
# published its list of adequate destinations, so this bundle permits a
# transfer only on an explicit licence basis.
#
# This bundle encodes that shape. It is a technical control, not legal advice.

package sheeled.eg

decision := {"decision": "ALLOW", "reason": "domestic processing"} if {
	input.destination == "EG"
} else := {"decision": "ALLOW", "reason": "ppc licence held"} if {
	input.destination != null
	input.legal_basis == "licence"
	not input.contains_special_category
} else := {"decision": "REDACT_THEN_ALLOW", "entities": input.redactable} if {
	input.destination != null
	input.legal_basis == "licence"
	input.contains_special_category
} else := {"decision": "ALLOW", "reason": "no transfer"} if {
	input.destination == null
} else := {"decision": "BLOCK", "reason": "Egypt requires a PDPC licence for any cross-border transfer"}

breach_notification := {
	"standard": "within 72 hours",
	"statutory_hours": 72,
	"note": "PDPL 151/2020 art.7: notify the PDPC within 72 hours (immediately for national-security breaches); tell data subjects within 3 working days.",
}

regulator := {
	"name": "Personal Data Protection Center (PDPC)",
	"law": "Personal Data Protection Law No. 151 of 2020",
}
