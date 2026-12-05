---- MODULE EditionRace ----
(* Verification job: check the design. The release rule under a race: two
   writers publish to one edition name. Safe says the winner's accepted
   inspection was live and its build window and concession held at commit.
   Dive checks Safe in every reachable state. *)
CONSTANT Weak
Writers == {"first", "second"}
VARIABLES waiting, live, preview, waiver, winner, supported, authorized
vars == <<waiting,live,preview,waiver,winner,supported,authorized>>
Init == /\ waiting = {} /\ live = TRUE /\ preview = TRUE /\ waiver = TRUE
        /\ winner = "empty" /\ supported = FALSE /\ authorized = FALSE
(* Both writers can prepare from the same accepted inspection and preview grant. *)
Claim == /\ winner = "empty" /\ live /\ preview /\ waiver
         /\ \E w \in Writers \ waiting : waiting' = waiting \cup {w}
         /\ UNCHANGED <<live,preview,waiver,winner,supported,authorized>>
Withdraw == /\ live /\ live' = FALSE
            /\ UNCHANGED <<waiting,preview,waiver,winner,supported,authorized>>
Expire == /\ preview /\ preview' = FALSE
          /\ UNCHANGED <<waiting,live,waiver,winner,supported,authorized>>
Revoke == /\ waiver /\ waiver' = FALSE
          /\ UNCHANGED <<waiting,live,preview,winner,supported,authorized>>
Commit == /\ winner = "empty" /\ (Weak \/ live) /\ preview /\ waiver
          /\ \E w \in waiting : winner' = w
          /\ supported' = live /\ authorized' = (preview /\ waiver)
          /\ UNCHANGED <<waiting,live,preview,waiver>>
Next == Claim \/ Withdraw \/ Expire \/ Revoke \/ Commit \/ UNCHANGED vars
Safe == winner = "empty" \/ (winner \in Writers /\ supported /\ authorized)
====
