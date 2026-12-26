(lambda (register aisdk)
  (define direct
    '("@opencode/ai/providers/openai" "@opencode/ai/providers/openai/responses"
      "@opencode/ai/providers/azure" "@opencode/ai/providers/azure/responses"))
  (define gateways
    (list "@opencode/ai/providers/cloudflare-ai-gateway"
          "@opencode/ai/providers/vercel-ai-gateway"
          (js-call aisdk "@ai-sdk/gateway")))

  (define (openai-id pkg id)
    (cond
      ((member pkg direct) id)
      ((and (string=? pkg "@opencode/ai/providers/amazon-bedrock/mantle/responses")
            (regexp-exec "^openai[.]" id))
       (substring id 7 (string-length id)))
      ((and (member pkg gateways) (regexp-exec "^openai/" id))
       (substring id 7 (string-length id)))
      (else #f)))

  (define (supports? id)
    (or (regexp-exec "gpt-6" id)
        (and (not (regexp-exec "-chat|-image" id))
             (regexp-exec "(^|[/.])gpt-5([.][1-6]([.:-]|$)|-(mini|nano)([.:-]|$)|$)" id))))

  (define (verbosity pkg model)
    (let ((id (openai-id pkg (string-downcase model))))
      (and id (supports? id) "low")))

  (for-each (lambda (kind) (js-call register kind "textVerbosity" verbosity))
            '("context" "compaction" "generate" "title")))
