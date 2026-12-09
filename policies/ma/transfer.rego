# Morocco outbound transfer policy.
#
# Morocco's Law 09-08 restricts transfer of personal data to a country that
# does not provide an adequate level of protection unless the data subject has
# given express consent or the CNDP has authorised the transfer. Sensitive
# categories generally require prior authorisation from the CNDP.
#
# A technical control, not legal advice.

package sheeled.ma

decision := {"decision": "ALLOW", "reason": "domestic processing"} if {
	input.destination == "MA"
} else := {"decision": "REDACT_THEN_ALLOW", "entities": input.redactable} if {
	input.destination != null
	input.contains_special_category
	input.legal_basis == "authorisation"
} else := {"decision": "REDACT_THEN_ALLOW", "entities": input.redactable} if {
	input.destination != null
	input.contains_special_category
	input.consent_documented
} else := {"decision": "ALLOW", "reason": "cndp authorisation"} if {
	input.destination != null
	input.legal_basis == "authorisation"
} else := {"decision": "ALLOW", "reason": "express consent"} if {
	input.destination != null
	input.consent_documented
} else := {"decision": "ALLOW", "reason": "no transfer"} if {
	input.destination == null
} else := {"decision": "BLOCK", "reason": "no CNDP authorisation or express consent for transfer"}

# Law 09-08 imposes no breach-notification duty at all — not to the CNDP, not
# to data subjects. A reform is expected to add one aligned with the GDPR but
# has no firm timetable. Reporting a significant incident is encouraged by the
# CNDP as a matter of diligence, but is not a legal obligation, so no breach
# window is encoded.
breach_notification := {
	"standard": "none",
	"statutory_hours": null,
	"note": "Law 09-08 has no regulator or data-subject breach-notification duty; CNDP encourages voluntary reporting.",
}

regulator := {
	"name": "Commission Nationale de controle de la protection des Donnees a caractere Personnel (CNDP)",
	"law": "Law No. 09-08",
}
