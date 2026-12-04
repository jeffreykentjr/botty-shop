---- MODULE Release ----
EXTENDS FiniteSets
CONSTANT Weak
Grounds == {"a", "b"}
VARIABLES proposed, observed, withdrawn, ruling, cited, required, frozen
vars == <<proposed, observed, withdrawn, ruling, cited, required, frozen>>
Init == /\ proposed = FALSE /\ observed = {} /\ withdrawn = {}
        /\ ruling = "open" /\ cited = {} /\ required = TRUE
        /\ frozen = [policy |-> FALSE, decision |-> "empty", claimed |-> FALSE, evidence |-> FALSE]
Propose == /\ ~proposed /\ proposed' = TRUE
           /\ UNCHANGED <<observed,withdrawn,ruling,cited,required,frozen>>
Inspect == /\ proposed /\ \E g \in Grounds \ observed : observed' = observed \cup {g}
           /\ UNCHANGED <<proposed,withdrawn,ruling,cited,required,frozen>>
Decide == /\ proposed /\ ruling' \in {"accept","reject"}
          /\ cited' \in SUBSET (observed \ withdrawn)
          /\ UNCHANGED <<proposed,observed,withdrawn,required,frozen>>
Withdraw == /\ \E g \in observed \ withdrawn : withdrawn' = withdrawn \cup {g}
            /\ UNCHANGED <<proposed,observed,ruling,cited,required,frozen>>
Reopen == /\ ruling' = "open" /\ cited' = {}
          /\ UNCHANGED <<proposed,observed,withdrawn,required,frozen>>
Policy == /\ required' = ~required
          /\ UNCHANGED <<proposed,observed,withdrawn,ruling,cited,frozen>>
Live == (cited \ withdrawn) # {}
Allowed == /\ ruling # "reject" /\ (cited = {} \/ Live)
           /\ (~required \/ (ruling = "accept" /\ Live))
Publish == /\ proposed /\ frozen.decision = "empty" /\ (Weak \/ Allowed)
           /\ frozen' = [policy |-> required, decision |-> ruling, claimed |-> (cited # {}), evidence |-> Live]
           /\ UNCHANGED <<proposed,observed,withdrawn,ruling,cited,required>>
Next == Propose \/ Inspect \/ Decide \/ Withdraw \/ Reopen \/ Policy \/ Publish
Safe == IF frozen.decision = "empty" THEN TRUE ELSE
        /\ frozen.decision # "reject"
        /\ (~frozen.claimed \/ frozen.evidence)
        /\ (~frozen.policy \/ (frozen.decision = "accept" /\ frozen.evidence))
====
