# Nigeria AML thresholds (informational).
#
# Under the Money Laundering (Prevention and Prohibition) Act 2022 s.11 a
# Currency Transaction Report is due for cash transactions above NGN 5,000,000
# for an individual and NGN 10,000,000 for a body corporate. Splitting a payment
# to stay below those lines is itself an offence (structuring). Sheeled surfaces
# these as flags; it does not file anything.

package sheeled.ng.aml

individual_ctr_threshold := 5000000

corporate_ctr_threshold := 10000000

flags contains {"reason": "at or above the individual currency-transaction reporting threshold"} if {
	input.amount >= individual_ctr_threshold
}

flags contains {"reason": "at or above the corporate currency-transaction reporting threshold"} if {
	input.amount >= corporate_ctr_threshold
}
