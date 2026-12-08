module View.HeldRequest exposing (heldRequestModal)

import Html exposing (..)
import Html.Attributes exposing (class, style)
import Html.Events exposing (onClick)
import Types exposing (..)


{-| Confirmation overlay for a request the server held back: a non-BWF live
score, a correction that wipes matches already played downstream, or a draw
from provisional standings.
-}
heldRequestModal : Sel -> Html Msg
heldRequestModal s =
    case s.confirmation of
        Nothing ->
            text ""

        Just pending ->
            let
                wording =
                    describe pending.request
            in
            div
                [ style "position" "fixed"
                , style "inset" "0"
                , style "background" "rgba(0,0,0,.5)"
                , style "display" "flex"
                , style "align-items" "center"
                , style "justify-content" "center"
                , style "z-index" "1000"
                ]
                [ div [ class "panel", style "max-width" "26rem" ]
                    [ h2 [] [ text wording.title ]
                    , p [] (subject wording.subject ++ [ text pending.reason ])
                    , div [ class "row", style "justify-content" "flex-end" ]
                        [ button [ class "secondary", onClick CancelHeld ] [ text "Annuler" ]
                        , button [ onClick ConfirmHeld ] [ text wording.confirmLabel ]
                        ]
                    ]
                ]


type alias Wording =
    { title : String
    , confirmLabel : String
    , subject : Maybe String
    }


describe : HeldRequest -> Wording
describe request =
    case request of
        HeldScore submission ->
            let
                score =
                    Just (String.fromInt submission.a ++ " – " ++ String.fromInt submission.b)
            in
            case submission.action of
                LiveScore ->
                    { title = "Score hors règles BWF", confirmLabel = "Forcer ce score", subject = score }

                ScoreCorrection ->
                    { title = "Correction en cascade", confirmLabel = "Corriger quand même", subject = score }

        HeldDraw _ ->
            { title = "Classement provisoire", confirmLabel = "Tirer quand même", subject = Nothing }


subject : Maybe String -> List (Html msg)
subject maybeSubject =
    case maybeSubject of
        Just label ->
            [ strong [] [ text label ], text " : " ]

        Nothing ->
            []
