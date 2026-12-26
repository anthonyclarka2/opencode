(require "theme.scm")
(define cycle-theme
  (let ((advance next))
    (lambda () (set-theme-scheme! (advance (theme-scheme))))))
(define (compact) (run-command! "session.compact"))
(define (route-changed kind) (log! kind))
