(provide next)
(define (next scheme)
  (case scheme
    ((system) 'light)
    ((light) 'dark)
    (else 'system)))
