-- 수집해서 뽑은 후보가 업무 소식인지 가른 결과 (work · company_life · off_work). NULL 은 아직 가르지 않은 것.
ALTER TABLE knowledge_candidates ADD COLUMN relevance TEXT;

-- 모순은 모두 사람에게 묻는다. 묻지 않고 닫아 둔 모순을 다시 연다.
UPDATE knowledge_checks SET stage = 3, state = 'open', resolved_at = NULL
 WHERE verdict = 'contradict' AND state = 'resolved' AND resolution IS NULL
   AND a IN (SELECT 'cand:' || id FROM knowledge_candidates WHERE status = 'disputed');
