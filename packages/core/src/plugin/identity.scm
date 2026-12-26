(lambda (register)
  (define (render lookup provider id)
    (js-call lookup
      (lambda (name)
        (string-append "# Your Model\n- Name: " name
                       "\n- Provider ID: " provider
                       "\n- Model ID: " id))))
  (when register
    (for-each (lambda (kind) (js-call register kind))
              '("context" "compaction" "generate")))
  render)
