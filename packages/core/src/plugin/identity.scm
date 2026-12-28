(lambda (register)
  (define (render lookup ref)
    (js-call lookup
      (lambda (name)
        (render-output
          (string-append "# Your Model\n- Name: " name
                         "\n- Provider ID: " (render-input-providerID ref)
                         "\n- Model ID: " (render-input-id ref))))))
  (when register
    (for-each (lambda (kind) (js-call register kind))
              '("context" "compaction" "generate")))
  render)
