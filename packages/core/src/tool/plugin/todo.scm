(lambda (items quote-json)
  (define todos (vector->list items))
  (define (with-status status)
    (filter (lambda (todo) (string=? (js-ref todo "status") status)) todos))
  (define active (with-status "in_progress"))
  (define (labeled values label)
    (if (null? values) '() (list (string-append (number->string (length values)) " " label))))
  (define (summary)
    (if (null? todos)
        "Todos cleared"
        (let ((counts
                (cons (string-append (number->string (length (with-status "completed"))) "/"
                                     (number->string (length todos)) " completed")
                      (append (labeled active "in progress")
                              (labeled (with-status "pending") "pending")
                              (labeled (with-status "cancelled") "cancelled")))))
          (string-append "Todos updated: " (string-join counts ", ")
                         (if (null? active) ""
                             (string-append
                               ". In progress: "
                               (string-join
                                 (map (lambda (todo) (js-call quote-json (js-ref todo "content"))) active)
                                 ", ")))))))
  (let ((result (js-obj "todos" items)))
    (js-obj "output" result "content" (summary) "metadata" result)))
