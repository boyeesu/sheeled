# Uganda outbound transfer policy.
#
# Uganda's Data Protection and Privacy Act 2019, s.19, permits transfer out of
# Uganda only where the destination provides adequate protection and the data
# subject consents (or another enumerated basis applies). The Act is
# extraterritorial: it applies to anyone processing Ugandan citizens' data.
#
# A technical control, not legal advice.

package sheeled.ug

# Sheeled treats Malabo ratifiers as offering adequate protection — Uganda has
# no published adequacy list, so this is a modelling assumption (docs/policy.md);
# the `ALLOW` on that basis still also requires documented consent.
malabo_ratifiers := {"GH", "RW", "SN"}

decision := {"decision": "ALLOW", "reason": "domestic processing"} if {
	input.destination == "UG"
} else := {"decision": "REDACT_THEN_ALLOW", "entities": input.redactable} if {
	input.destination != null
	input.contains_special_category
	input.consent_documented
} else := {"decision": "ALLOW", "reason": "adequate protection and consent"} if {
	input.destination != null
	malabo_ratifiers[input.destination]
	input.consent_documented
} else := {"decision": "ALLOW", "reason": "documented consent"} if {
	input.destination != null
	input.consent_documented
	not input.contains_special_category
} else := {"decision": "ALLOW", "reason": "no transfer"} if {
	input.destination == null
} else := {"decision": "BLOCK", "reason": "no adequate protection or consent for transfer"}

# DPPA 2019 s.23 requires notification "immediately" — the Act sets no numbered
# grace period. Treat "immediately" as hours, not days. No 72h clock is encoded.
breach_notification := {
	"standard": "immediately",
	"statutory_hours": null,
	"note": "Uganda DPPA 2019 s.23: notify the PDPO immediately; the regulator decides whether data subjects are told.",
}

regulator := {
	"name": "Personal Data Protection Office (PDPO)",
	"law": "Data Protection and Privacy Act 2019 (Cap. 97)",
}
