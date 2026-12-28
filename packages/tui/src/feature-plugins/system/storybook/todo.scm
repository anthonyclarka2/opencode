(lambda (action input open)
  (define (outstanding? todo)
    (let ((status (js-ref todo "status")))
      (or (string=? status "pending") (string=? status "in_progress"))))
  (define (view items)
    (let ((count (vector-length items)))
      (cond
        ((zero? count) #f)
        ((<= count 2) (js-obj "title" "Todo" "items" items))
        (open (js-obj "title" "Todo" "disclosure" "open" "items" items))
        (else
          (js-obj "title" "Todo"
                  "disclosure" "closed"
                  "summary" (string-append
                              (number->string (length (filter outstanding? (vector->list items))))
                              " remaining")
                  "items" #())))))
  (cond
    ((string=? action "view") (view input))
    ((string=? action "toggle") (if (> input 2) (not open) open))
    (else (error "Unknown todo sidebar action" action))))
