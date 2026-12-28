;; Built-in Goal pill presentation and menu actions. The host owns dispatch.
(define (action command label)
  (hash "action" command "label" label))

(define clear (hash "action" "clear" "label" "clear" "variant" "danger"))

(define (view label status icon tone color actions)
  (hash "label" label "status" status "icon" icon "tone" tone "color" color "actions" actions))

(hash
  "active" (view "active" "statusActive" "active" "accent" "text-interactive"
                 (list (action "pause" "pause") clear))
  "paused" (view "paused" "statusPaused" "paused" "warning" "status-warning"
                 (list (action "resume" "resume") clear))
  "complete" (view "reached" "statusFinished" "complete" "success" "status-success"
                   (list (action "clear" "dismiss"))))
