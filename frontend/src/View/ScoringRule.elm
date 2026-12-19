module View.ScoringRule exposing (scoringRuleToggle)

import Html exposing (Html, input, label, text)
import Html.Attributes exposing (checked, class, title, type_)
import Html.Events exposing (onCheck)
import Types exposing (Msg(..), ScoringRule(..))


{-| Switch between BWF rules and free scoring, at any time. -}
scoringRuleToggle : ScoringRule -> Html Msg
scoringRuleToggle rule =
    label [ class "muted", title "Coché : tout score avec un vainqueur termine le match, sans confirmation" ]
        [ input [ type_ "checkbox", checked (rule == Free), onCheck ruleFromCheck ] []
        , text " Score libre (hors règles BWF)"
        ]


ruleFromCheck : Bool -> Msg
ruleFromCheck isFree =
    if isFree then
        SetScoringRule Free

    else
        SetScoringRule Bwf
