(lambda (operation skills . args)
  (define (id skill) (vector-ref skill 0))
  (define (name skill) (vector-ref skill 1))
  (define (description skill) (vector-ref skill 2))
  (define (eligible? skill) (and (string? (description skill)) (vector-ref skill 3)))
  (define (summary skill) (vector (id skill) (name skill) (description skill)))
  (define (select id<?)
    (let ((eligible (filter eligible? (vector->list skills))))
      (list->vector
        (map summary
          (list-sort (lambda (a b) (js-call id<? (id a) (id b))) eligible)))))
  (define (skill-lines skill)
    (list "  <skill>"
          (string-append "    <id>" (id skill) "</id>")
          (string-append "    <name>" (name skill) "</name>")
          (string-append "    <description>" (description skill) "</description>")
          "  </skill>"))
  (define (entries) (apply append (map skill-lines (vector->list skills))))
  (define (initial)
    (string-join
      (append
        '("Skills provide specialized instructions and workflows for specific tasks."
          "Use the skill tool to load a skill when a task matches its description."
          "The user may also invoke a skill directly. When that happens, its instructions appear in the conversation as a <skill_content> block, the same shape the skill tool returns. A skill that is already present this way does not need to be invoked again.")
        (if (zero? (vector-length skills))
            '("No skills are currently available.")
            (append '("<available_skills>") (entries) '("</available_skills>"))))
      "\n"))
  (cond
    ((string=? operation "select") (select (car args)))
    ((string=? operation "entries") (list->vector (entries)))
    ((string=? operation "initial") (initial))
    ((string=? operation "removed")
      "Skill guidance is no longer available. Do not use any previously listed skill.")
    (else (error "Unknown skill instructions operation" operation))))
